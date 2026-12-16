//! The authentication engine: owns the models, the camera and the lockout state.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use facegate_camera::SensorKind;
use facegate_camera::capture::Camera;
use facegate_core::config::{CameraPolicy, Config};
use facegate_core::embedding::{Embedding, best_match};
use facegate_core::frame::GrayFrame;
use facegate_core::ipc::{Event, FaceInfo, Outcome, Preview, Response};
use facegate_core::store::{self, FaceTemplate, SealKey, UserStore};
use facegate_emitter::EmitterConfig;
use facegate_vision::liveness::{self, StrobeEvidence, StrobePolicy};
use facegate_vision::{Detection, FaceSample, MODEL_ID, Pipeline};
use tracing::{debug, info, warn};

use crate::bus::Bus;

/// Mean brightness below which a frame always counts as unlit (shutter closed, or emitter off in the dark).
const DARK_FRAME: f32 = 12.0;
/// A frame darker than this fraction of the last lit frame is the emitter's off phase.
/// Needed in daylight, where sunlight's infrared lifts the off phase well above [`DARK_FRAME`]
/// (measured: on ≈ 61, off ≈ 23 at 08:40; off ≈ 3.5 at night).
const UNLIT_RATIO: f32 = 0.7;
/// Per unlit frame, the remembered lit level decays by this factor, so a lasting drop in
/// light (lamp switched off) is not mistaken for a strobe for long.
const LIT_LEVEL_DECAY: f32 = 0.85;
/// Embeddings stored per enrolled face.
const ENROLL_SAMPLES: usize = 8;
/// Time allowed for enrolment.
const ENROLL_TIMEOUT: Duration = Duration::from_secs(25);
/// Minimum pose difference between enrolment samples (see [`pose`]).
const ENROLL_POSE_STEP: f32 = 0.05;
/// Lit frames without a single unlit frame before we conclude the emitter does not strobe.
const STROBE_GRACE_FRAMES: usize = 6;
/// Side of the enrolment preview image.
const PREVIEW_SIZE: usize = 128;

#[derive(Debug, Default)]
struct Lockout {
    failures: u32,
    until: Option<Instant>,
}

/// The camera chosen for capture, cached between attempts.
#[derive(Debug, Clone)]
struct Choice {
    device: PathBuf,
    usb_id: Option<String>,
}

#[derive(Debug)]
pub struct Engine {
    pub config: Config,
    pub state_dir: PathBuf,
    pipeline: Result<Pipeline, String>,
    /// Serialises camera use: one attempt at a time.
    camera: Mutex<Option<Choice>>,
    lockouts: Mutex<HashMap<String, Lockout>>,
    /// When each user last authenticated without their face (password), since boot.
    passwords: Mutex<HashMap<String, Instant>>,
    /// Copy of `passwords` in /run, so a daemon restart (an update) is not a
    /// restart of the computer; a reboot clears it.
    password_file: Option<PathBuf>,
    /// Users with an enrolment authorisation (polkit) in progress: their polkit
    /// prompt must be answered with the password, never the face.
    password_only: Mutex<HashSet<String>>,
    strobe: StrobePolicy,
    /// Progress reports for on-screen overlays.
    pub bus: Bus,
    /// Encrypts the template files, when systemd provides it.
    pub key: Option<SealKey>,
}

/// PAM service of polkit's authentication agent helper.
const POLKIT_SERVICE: &str = "polkit-1";

/// See [`Engine::password_only`].
#[derive(Debug)]
pub struct PasswordOnly<'a> {
    engine: &'a Engine,
    user: String,
}

impl Drop for PasswordOnly<'_> {
    fn drop(&mut self) {
        self.engine.password_only.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.user);
    }
}

/// Outcome of scanning frames for a matching face.
#[derive(Debug)]
enum Scan {
    Matched(f32),
    NoMatch(f32),
    Spoof,
    NoStrobe,
    NoFace,
    Dark,
}

/// One lit frame and what was found in it.
struct Observation {
    frame: GrayFrame,
    sample: Option<FaceSample>,
    /// Emitter response, when the previous frame was the unlit phase.
    evidence: Option<StrobeEvidence>,
}

/// A streaming camera plus the per-attempt state.
struct Session<'a> {
    cam: Camera,
    pipeline: &'a Pipeline,
    /// Previous frame and whether it was unlit.
    prev: Option<(GrayFrame, bool)>,
    hint: Option<Detection>,
    /// Mean brightness of recent lit frames (0 = none yet).
    lit_level: f32,
    lit_frames: usize,
    unlit_frames: usize,
}

/// Whether a frame with brightness `mean` is the emitter's off phase, given the
/// brightness of recent lit frames (`lit_level`, 0 if none yet).
fn is_unlit(mean: f32, lit_level: f32) -> bool {
    mean < DARK_FRAME || (lit_level > 0.0 && mean < lit_level * UNLIT_RATIO)
}

impl Session<'_> {
    /// Next lit frame (`None` for unlit frames, which are kept for strobe comparison).
    fn next(&mut self) -> Result<Option<Observation>, Response> {
        let frame =
            self.cam.frame().map_err(|e| Response::Unavailable { reason: format!("capture: {e}") })?;
        let mean = frame.mean();
        if is_unlit(mean, self.lit_level) {
            self.unlit_frames += 1;
            self.lit_level *= LIT_LEVEL_DECAY;
            self.prev = Some((frame, true));
            return Ok(None);
        }
        self.lit_level = mean;
        self.lit_frames += 1;
        let err = |e: facegate_vision::Error| Response::Unavailable { reason: e.to_string() };
        let face = self.pipeline.locate(&frame, self.hint.as_ref()).map_err(err)?;
        // Lost the tracked face: retry with a full search before giving up on this frame.
        let face = match face {
            None if self.hint.is_some() => self.pipeline.locate(&frame, None).map_err(err)?,
            f => f,
        };
        self.hint = face;
        let sample = match face {
            Some(f) => self.pipeline.embed(&frame, f).map_err(err)?,
            None => None,
        };
        let evidence = match (&sample, &self.prev) {
            (Some(s), Some((prev, true))) => liveness::strobe_evidence(&frame, prev, &s.detection),
            _ => None,
        };
        self.prev = Some((frame.clone(), false));
        Ok(Some(Observation { frame, sample, evidence }))
    }

    /// Whether the emitter has been seen strobing (or is presumed absent).
    fn strobes(&self) -> bool {
        self.unlit_frames > 0
    }
}

/// Head pose proxy from the five landmarks: (yaw, pitch), both relative to the eye distance.
fn pose(d: &Detection) -> (f32, f32) {
    let [re, le, nose, _, _] = d.landmarks;
    let mid = ((re.0 + le.0) / 2.0, (re.1 + le.1) / 2.0);
    let eye = ((re.0 - le.0).powi(2) + (re.1 - le.1).powi(2)).sqrt().max(1.0);
    ((nose.0 - mid.0) / eye, (nose.1 - mid.1) / eye)
}

/// Square, mirrored preview around the face (or the frame centre).
fn preview(frame: &GrayFrame, face: Option<&Detection>) -> Preview {
    let (cx, cy, side) = match face {
        Some(f) => (f.x + f.width / 2.0, f.y + f.height / 2.0, f.width.max(f.height) * 1.8),
        None => (frame.width as f32 / 2.0, frame.height as f32 / 2.0, frame.height as f32),
    };
    let scale = side / PREVIEW_SIZE as f32;
    let mut px = Vec::with_capacity(PREVIEW_SIZE * PREVIEW_SIZE);
    for y in 0..PREVIEW_SIZE {
        for x in 0..PREVIEW_SIZE {
            // Mirror horizontally so moving left moves the picture left, like a mirror.
            let sx = cx + ((PREVIEW_SIZE - 1 - x) as f32 - PREVIEW_SIZE as f32 / 2.0) * scale;
            let sy = cy + (y as f32 - PREVIEW_SIZE as f32 / 2.0) * scale;
            px.push(frame.sample(sx, sy).clamp(0.0, 255.0) as u8);
        }
    }
    Preview::encode(PREVIEW_SIZE as u32, PREVIEW_SIZE as u32, &px)
}

impl Engine {
    pub fn new(config: Config, state_dir: PathBuf) -> Self {
        let t = Instant::now();
        let pipeline = Pipeline::load(&config.recognition.model_dir).map_err(|e| e.to_string());
        match &pipeline {
            Ok(_) => info!(elapsed = ?t.elapsed(), "models loaded"),
            Err(e) => warn!(error = %e, "models unavailable; face authentication disabled"),
        }
        if !config.security.require_liveness {
            warn!("security.require_liveness = false: faces are accepted without the strobe liveness check");
        }
        Self::with_pipeline(config, state_dir, pipeline)
    }

    pub fn with_pipeline(config: Config, state_dir: PathBuf, pipeline: Result<Pipeline, String>) -> Self {
        Self {
            config,
            state_dir,
            pipeline,
            camera: Mutex::new(None),
            lockouts: Mutex::new(HashMap::new()),
            passwords: Mutex::new(HashMap::new()),
            password_file: None,
            password_only: Mutex::new(HashSet::new()),
            strobe: StrobePolicy::default(),
            bus: Bus::default(),
            key: None,
        }
    }

    fn pipeline(&self) -> Result<&Pipeline, Response> {
        self.pipeline
            .as_ref()
            .map_err(|e| Response::Unavailable { reason: format!("models unavailable: {e}") })
    }

    /// Choose the capture device according to the configuration, reusing the cached choice.
    fn choose(&self, cached: &mut Option<Choice>) -> Result<Choice, Response> {
        if let Some(c) = cached.as_ref().filter(|c| c.device.exists()) {
            return Ok(c.clone());
        }
        let cams = facegate_camera::list_system()
            .map_err(|e| Response::Unavailable { reason: format!("listing cameras: {e}") })?;
        let choice = if let Some(d) = &self.config.camera.device {
            let usb_id = cams.iter().find(|c| &c.device == d).and_then(|c| c.usb_id.clone());
            Choice { device: d.clone(), usb_id }
        } else {
            let pick = |kind| cams.iter().find(|c| c.kind == kind);
            let cam = pick(SensorKind::Infrared)
                .or_else(|| {
                    (self.config.camera.policy == CameraPolicy::AllowRgb)
                        .then(|| pick(SensorKind::Rgb))
                        .flatten()
                })
                .ok_or_else(|| Response::Unavailable {
                    reason: "no suitable camera (IR required by policy)".into(),
                })?;
            Choice { device: cam.device.clone(), usb_id: cam.usb_id.clone() }
        };
        info!(device = %choice.device.display(), usb_id = ?choice.usb_id, "camera selected");
        *cached = Some(choice.clone());
        Ok(choice)
    }

    /// Emitter configurations for a camera: local files first, else the built-in database.
    fn emitter_configs(&self, choice: &Choice) -> Vec<EmitterConfig> {
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.config.camera.emitter_dir) {
            for path in
                entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "toml"))
            {
                match std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|t| toml::from_str::<EmitterConfig>(&t).map_err(|e| e.to_string()))
                {
                    Ok(c) if c.matches(&choice.device, choice.usb_id.as_deref()) => found.push(c),
                    Ok(_) => {}
                    Err(e) => warn!(config = %path.display(), error = %e, "bad emitter config"),
                }
            }
        }
        if found.is_empty()
            && let Some(c) = choice.usb_id.as_deref().and_then(facegate_emitter::database::emitter_for)
        {
            debug!("using emitter control from the hardware database");
            found.push(c);
        }
        found
    }

    fn open_session<'a>(&self, pipeline: &'a Pipeline, choice: &Choice) -> Result<Session<'a>, Response> {
        if self.config.camera.enable_emitter {
            for c in self.emitter_configs(choice) {
                if let Err(e) = c.apply_to(&choice.device) {
                    warn!(error = %e, "emitter apply failed");
                }
            }
        }
        let mut cam = Camera::open(&choice.device)
            .map_err(|e| Response::Unavailable { reason: format!("{}: {e}", choice.device.display()) })?;
        for _ in 0..self.config.camera.warmup_frames {
            cam.frame().map_err(|e| Response::Unavailable { reason: format!("capture: {e}") })?;
        }
        Ok(Session { cam, pipeline, prev: None, hint: None, lit_level: 0.0, lit_frames: 0, unlit_frames: 0 })
    }

    fn scan(
        &self,
        session: &mut Session<'_>,
        templates: &[Embedding],
        deadline: Instant,
        on_face: &mut dyn FnMut(bool),
    ) -> Result<Scan, Response> {
        let rec = &self.config.recognition;
        let need_live = self.config.security.require_liveness;
        let (mut streak, mut best, mut saw_face) = (0u32, f32::MIN, false);
        let (mut live, mut spoof, mut matched_not_live) = (0u32, 0u32, false);
        let mut in_view = None;
        while Instant::now() < deadline {
            let Some(obs) = session.next()? else { continue };
            if need_live && !session.strobes() && session.lit_frames >= STROBE_GRACE_FRAMES {
                return Ok(Scan::NoStrobe);
            }
            if in_view != Some(obs.sample.is_some()) {
                in_view = Some(obs.sample.is_some());
                on_face(obs.sample.is_some());
            }
            let Some(sample) = obs.sample else {
                streak = 0;
                continue;
            };
            saw_face = true;
            let sim = best_match(&sample.embedding, templates)
                .map_err(|e| Response::Unavailable { reason: e.to_string() })?
                .map_or(f32::MIN, |m| m.similarity);
            best = best.max(sim);
            if let Some(ev) = obs.evidence {
                if ev.is_live(&self.strobe) {
                    live += 1;
                } else {
                    spoof += 1;
                }
            }
            debug!(similarity = sim, evidence = ?obs.evidence, mean = obs.frame.mean(), "frame");
            if sim < rec.threshold {
                streak = 0;
                continue;
            }
            streak += 1;
            if streak >= rec.required_matches {
                if !need_live || (live > 0 && live >= spoof) {
                    return Ok(Scan::Matched(sim));
                }
                matched_not_live = true;
                if spoof >= 3 && live == 0 {
                    return Ok(Scan::Spoof);
                }
            }
        }
        Ok(if matched_not_live {
            Scan::Spoof
        } else if saw_face {
            Scan::NoMatch(best)
        } else if session.lit_frames > 0 {
            Scan::NoFace
        } else {
            Scan::Dark
        })
    }

    fn locked_out(&self, user: &str) -> bool {
        let mut map = self.lockouts.lock().unwrap_or_else(|e| e.into_inner());
        let Some(l) = map.get_mut(user) else { return false };
        match l.until {
            Some(t) if Instant::now() < t => true,
            Some(_) => {
                *l = Lockout::default();
                false
            }
            None => false,
        }
    }

    fn record(&self, user: &str, success: bool) {
        let mut map = self.lockouts.lock().unwrap_or_else(|e| e.into_inner());
        if success {
            map.remove(user);
            return;
        }
        let sec = &self.config.security;
        let l = map.entry(user.to_owned()).or_default();
        l.failures += 1;
        if sec.lockout_after > 0 && l.failures >= sec.lockout_after {
            l.until = Some(Instant::now() + Duration::from_secs(u64::from(sec.lockout_secs)));
            warn!(user, "face authentication locked after repeated failures");
        }
    }

    /// Why the password is needed before face authentication may run, if it is.
    fn password_needed(&self, user: &str) -> Option<String> {
        let sec = &self.config.security;
        let map = self.passwords.lock().unwrap_or_else(|e| e.into_inner());
        match map.get(user) {
            None if sec.password_after_boot => {
                Some("type your password once after a restart to turn Face Unlock on".into())
            }
            Some(t)
                if sec.password_interval_hours > 0
                    && t.elapsed() > Duration::from_secs(u64::from(sec.password_interval_hours) * 3600) =>
            {
                Some(format!(
                    "type your password: Face Unlock asks for it every {} hours",
                    sec.password_interval_hours
                ))
            }
            _ => None,
        }
    }

    /// The user's KWallet secret (see [`store::wallet_secret`]).
    pub fn wallet_secret(&self, user: &str) -> Response {
        let Some(key) = &self.key else {
            return Response::Unavailable {
                reason: "templates are not encrypted; run `sudo facegate-keygen` first".into(),
            };
        };
        match store::wallet_secret(&self.state_dir, user, key) {
            Ok(secret) => {
                info!(user, "wallet secret handed out");
                Response::Secret { secret: facegate_core::ipc::Secret(secret) }
            }
            Err(e) => {
                warn!(user, error = %e, "wallet secret unavailable");
                Response::Error { reason: e.to_string() }
            }
        }
    }

    /// The user proved themself another way (password): re-arm face authentication.
    /// Keep the password times in `path` (under /run) and load the ones there.
    pub fn keep_passwords_in(&mut self, path: PathBuf) {
        let now = std::time::SystemTime::now();
        let saved: HashMap<String, u64> =
            std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut map = self.passwords.lock().unwrap_or_else(|e| e.into_inner());
        for (user, at) in saved {
            let at = std::time::UNIX_EPOCH + Duration::from_secs(at);
            let age = now.duration_since(at).unwrap_or_default();
            if let Some(t) = Instant::now().checked_sub(age) {
                map.insert(user, t);
            }
        }
        if !map.is_empty() {
            info!(users = map.len(), "passwords typed since boot remembered");
        }
        drop(map);
        self.password_file = Some(path);
    }

    fn save_passwords(&self, map: &HashMap<String, Instant>) {
        let Some(path) = &self.password_file else { return };
        let now = std::time::SystemTime::now();
        let saved: HashMap<&str, u64> = map
            .iter()
            .filter_map(|(user, t)| {
                let at = now.checked_sub(t.elapsed())?.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some((user.as_str(), at.as_secs()))
            })
            .collect();
        let tmp = path.with_extension("tmp");
        let written = serde_json::to_vec(&saved)
            .map_err(std::io::Error::other)
            .and_then(|json| {
                use std::io::Write as _;
                use std::os::unix::fs::OpenOptionsExt as _;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&tmp)?;
                f.write_all(&json)
            })
            .and_then(|()| std::fs::rename(&tmp, path));
        if let Err(e) = written {
            warn!(error = %e, path = %path.display(), "cannot save password times");
        }
    }

    pub fn password_confirmed(&self, user: &str) -> Response {
        {
            let mut map = self.passwords.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(user.to_owned(), Instant::now());
            self.save_passwords(&map);
        }
        let cleared = self.lockouts.lock().unwrap_or_else(|e| e.into_inner()).remove(user).is_some();
        info!(user, cleared_lockout = cleared, "password confirmed");
        Response::Done
    }

    /// While the guard lives, `user`'s polkit prompts refuse the face (adding a
    /// face must be confirmed with the password, as with Touch ID).
    pub fn password_only(&self, user: &str) -> PasswordOnly<'_> {
        self.password_only.lock().unwrap_or_else(|e| e.into_inner()).insert(user.to_owned());
        PasswordOnly { engine: self, user: user.to_owned() }
    }

    pub fn authenticate(&self, user: &str, service: &str) -> Response {
        let started = Instant::now();
        if !self.config.core.enabled {
            return Response::Unavailable { reason: "face authentication is disabled".into() };
        }
        if service == POLKIT_SERVICE
            && self.password_only.lock().unwrap_or_else(|e| e.into_inner()).contains(user)
        {
            return Response::Unavailable { reason: "adding a face needs your password".into() };
        }
        if self.locked_out(user) {
            return Response::Unavailable { reason: "too many failed attempts; try again later".into() };
        }
        let store = match store::load(&self.state_dir, user, self.key.as_ref()) {
            Ok(None) => return Response::NotEnrolled,
            Ok(Some(s)) => s,
            Err(e) => {
                warn!(user, error = %e, "cannot load templates");
                return Response::Unavailable { reason: "template store error".into() };
            }
        };
        if store.model_id != MODEL_ID {
            return Response::Unavailable {
                reason: "templates were made with another model; re-enrol".into(),
            };
        }
        let templates: Vec<Embedding> = store.embeddings().cloned().collect();
        if templates.is_empty() {
            return Response::NotEnrolled;
        }
        if let Some(reason) = self.password_needed(user) {
            info!(user, service, "face authentication needs the password first");
            return Response::Unavailable { reason };
        }
        let pipeline = match self.pipeline() {
            Ok(p) => p,
            Err(r) => return r,
        };
        let mut camera = self.camera.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = started + Duration::from_secs(u64::from(self.config.core.timeout_secs));
        self.bus.emit(&Event::AuthStarted { user: user.to_owned(), service: service.to_owned() });
        let mut on_face = |found| self.bus.emit(&Event::AuthFace { user: user.to_owned(), found });
        let scan = self.choose(&mut camera).and_then(|choice| {
            let mut session = self.open_session(pipeline, &choice)?;
            self.scan(&mut session, &templates, deadline, &mut on_face)
        });
        drop(camera);
        let shown = match &scan {
            Ok(Scan::Matched(_)) => (Outcome::Success, "Recognised"),
            Ok(Scan::NoMatch(_)) => (Outcome::Failure, "Not recognised"),
            Ok(Scan::Spoof) => (Outcome::Failure, "Liveness check failed"),
            Ok(Scan::NoStrobe) => (Outcome::Unavailable, "IR light not detected"),
            Ok(Scan::NoFace) => (Outcome::Unavailable, "No face seen"),
            Ok(Scan::Dark) => (Outcome::Unavailable, "Camera is covered"),
            Err(_) => (Outcome::Unavailable, "Camera unavailable"),
        };
        self.bus.emit(&Event::AuthFinished {
            user: user.to_owned(),
            outcome: shown.0,
            message: shown.1.to_owned(),
        });
        let response = match scan {
            Ok(Scan::Matched(similarity)) => {
                self.record(user, true);
                Response::Success { similarity }
            }
            Ok(Scan::NoMatch(best)) => {
                self.record(user, false);
                Response::Failure { reason: format!("face not recognised (best similarity {best:.2})") }
            }
            Ok(Scan::Spoof) => {
                self.record(user, false);
                Response::Failure {
                    reason: "liveness check failed: face not lit by the camera's IR emitter".into(),
                }
            }
            Ok(Scan::NoStrobe) => Response::Unavailable {
                reason: "this camera does not strobe its IR emitter, so liveness cannot be checked \
                         (see security.require_liveness)"
                    .into(),
            },
            Ok(Scan::NoFace) => Response::Unavailable { reason: "no face detected".into() },
            Ok(Scan::Dark) => Response::Unavailable {
                reason: "camera image is dark: privacy shutter closed or IR emitter off".into(),
            },
            Err(r) => r,
        };
        info!(user, service, elapsed = ?started.elapsed(), result = ?response, "authentication");
        response
    }

    /// Guided enrolment. `progress` receives non-final messages; if it returns
    /// `false` (client gone), enrolment is abandoned. Overlays follow along
    /// through the event bus; `client_ui` (the client asked for previews, so it
    /// draws its own progress) tells them they need not.
    pub fn enroll(
        &self,
        user: &str,
        label: &str,
        client_ui: bool,
        progress: &mut dyn FnMut(Response) -> bool,
    ) -> Response {
        self.bus.emit(&Event::EnrollStarted { user: user.to_owned(), client_ui });
        let mut relay = |r: Response| {
            if let Response::Progress { done, needed, hint, preview } = &r {
                self.bus.emit(&Event::EnrollProgress {
                    user: user.to_owned(),
                    done: *done,
                    needed: *needed,
                    hint: hint.clone(),
                    preview: preview.clone(),
                });
            }
            // The overlay needs the preview even when the client does not.
            progress(match r {
                Response::Progress { done, needed, hint, preview: _ } if !client_ui => {
                    Response::Progress { done, needed, hint, preview: None }
                }
                r => r,
            })
        };
        let want_preview = client_ui || self.bus.watches_enrolment_of(user);
        let response = self.enroll_inner(user, label, want_preview, &mut relay);
        let (ok, message) = match &response {
            Response::Enrolled { .. } => (true, "Face Unlock is ready".to_owned()),
            Response::Error { reason } | Response::Unavailable { reason } | Response::Denied { reason } => {
                (false, reason.clone())
            }
            other => (false, format!("{other:?}")),
        };
        self.bus.emit(&Event::EnrollFinished { user: user.to_owned(), ok, message });
        response
    }

    fn enroll_inner(
        &self,
        user: &str,
        label: &str,
        want_preview: bool,
        progress: &mut dyn FnMut(Response) -> bool,
    ) -> Response {
        let pipeline = match self.pipeline() {
            Ok(p) => p,
            Err(r) => return r,
        };
        let mut store = match store::load(&self.state_dir, user, self.key.as_ref()) {
            Ok(Some(s)) if s.model_id == MODEL_ID => s,
            Ok(_) => UserStore::new(MODEL_ID),
            Err(e) => return Response::Error { reason: e.to_string() },
        };
        let mut camera = self.camera.lock().unwrap_or_else(|e| e.into_inner());
        let mut session = match self.choose(&mut camera).and_then(|c| self.open_session(pipeline, &c)) {
            Ok(s) => s,
            Err(r) => return r,
        };
        let need_live = self.config.security.require_liveness;
        let deadline = Instant::now() + ENROLL_TIMEOUT;
        let mut samples: Vec<(Embedding, (f32, f32))> = Vec::new();
        let mut last_hint = String::new();
        while samples.len() < ENROLL_SAMPLES && Instant::now() < deadline {
            let obs = match session.next() {
                Ok(Some(o)) => o,
                Ok(None) => continue,
                Err(r) => return r,
            };
            if need_live && !session.strobes() && session.lit_frames >= STROBE_GRACE_FRAMES {
                return Response::Error {
                    reason: "this camera does not strobe its IR emitter; liveness cannot be checked".into(),
                };
            }
            let face = obs.sample.as_ref().map(|s| s.detection);
            let rel_width = face.map_or(0.0, |f| f.width / obs.frame.width as f32);
            let hint = match &obs.sample {
                None => "Position your face in the circle",
                Some(_) if rel_width < 0.12 => "Move a little closer",
                Some(_) if rel_width > 0.55 => "Move a little further away",
                Some(s) if s.detection.score < 0.8 => "Look at the camera",
                Some(_) if need_live && obs.evidence.is_some_and(|e| !e.is_live(&self.strobe)) => {
                    "Hold still, checking the IR light"
                }
                Some(s) => {
                    let p = pose(&s.detection);
                    let live_ok = !need_live || obs.evidence.is_some_and(|e| e.is_live(&self.strobe));
                    let novel = samples
                        .iter()
                        .all(|(_, q)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt() >= ENROLL_POSE_STEP);
                    if live_ok && (samples.len() < 2 || novel) {
                        samples.push((s.embedding.clone(), p));
                    }
                    if samples.len() < 2 {
                        "Look straight at the camera"
                    } else {
                        "Slowly move your head in a circle"
                    }
                }
            };
            let msg = Response::Progress {
                done: samples.len(),
                needed: ENROLL_SAMPLES,
                hint: hint.to_owned(),
                preview: want_preview.then(|| preview(&obs.frame, face.as_ref())),
            };
            if !progress(msg) {
                info!(user, "enrolment cancelled by client");
                return Response::Error { reason: "cancelled".into() };
            }
            last_hint = hint.to_owned();
        }
        let lit_frames = session.lit_frames;
        drop(session);
        if samples.len() < ENROLL_SAMPLES {
            let reason = if lit_frames == 0 {
                "camera image is dark: open the privacy shutter / configure the IR emitter".to_owned()
            } else {
                format!("only {} of {ENROLL_SAMPLES} samples captured: {last_hint}", samples.len())
            };
            return Response::Error { reason };
        }
        let id = store.faces.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let embeddings: Vec<Embedding> = samples.into_iter().map(|(e, _)| e).collect();
        let count = embeddings.len();
        store.faces.push(FaceTemplate { id, label: label.to_owned(), created: store::now(), embeddings });
        match store::save(&self.state_dir, user, &store, self.key.as_ref()) {
            Ok(()) => {
                info!(user, id, "face enrolled");
                Response::Enrolled { id, samples: count }
            }
            Err(e) => Response::Error { reason: e.to_string() },
        }
    }

    pub fn list(&self, user: &str) -> Response {
        match store::load(&self.state_dir, user, self.key.as_ref()) {
            Ok(None) => Response::Faces { faces: Vec::new() },
            Ok(Some(s)) => Response::Faces {
                faces: s
                    .faces
                    .iter()
                    .map(|f| FaceInfo {
                        id: f.id,
                        label: f.label.clone(),
                        created: f.created,
                        samples: f.embeddings.len(),
                    })
                    .collect(),
            },
            Err(e) => Response::Error { reason: e.to_string() },
        }
    }

    pub fn remove(&self, user: &str, id: Option<u32>) -> Response {
        let result = match id {
            None => store::delete(&self.state_dir, user).map(usize::from),
            Some(id) => match store::load(&self.state_dir, user, self.key.as_ref()) {
                Ok(Some(mut s)) => {
                    let before = s.faces.len();
                    s.faces.retain(|f| f.id != id);
                    let removed = before - s.faces.len();
                    if s.faces.is_empty() {
                        store::delete(&self.state_dir, user).map(|_| removed)
                    } else {
                        store::save(&self.state_dir, user, &s, self.key.as_ref()).map(|()| removed)
                    }
                }
                Ok(None) => Ok(0),
                Err(e) => Err(e),
            },
        };
        match result {
            Ok(count) => {
                info!(user, ?id, count, "faces removed");
                Response::Removed { count }
            }
            Err(e) => Response::Error { reason: e.to_string() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(landmarks: [(f32, f32); 5]) -> Detection {
        Detection { x: 0.0, y: 0.0, width: 100.0, height: 100.0, score: 0.9, landmarks }
    }

    /// Replays a frame-brightness sequence through the lit/unlit classifier.
    fn classify(means: &[f32]) -> Vec<bool> {
        let mut level = 0.0;
        means
            .iter()
            .map(|&m| {
                let unlit = is_unlit(m, level);
                level = if unlit { level * LIT_LEVEL_DECAY } else { m };
                unlit
            })
            .collect()
    }

    #[test]
    fn strobe_detected_at_night_and_in_daylight() {
        // Night (measured): off phase near black.
        assert_eq!(classify(&[58.0, 3.5, 60.0, 3.4, 61.0]), [false, true, false, true, false]);
        // Daylight (measured 2026-12-09 08:40): off phase lifted to ~23 by sunlight.
        assert_eq!(
            classify(&[41.4, 56.9, 24.5, 61.6, 22.1, 60.1, 22.3]),
            [false, false, true, false, true, false, true]
        );
    }

    #[test]
    fn steady_camera_is_never_unlit_and_closed_shutter_always_is() {
        assert!(classify(&[50.0, 49.0, 51.0, 48.0, 50.0]).iter().all(|u| !u));
        assert!(classify(&[2.0, 2.1, 1.9]).iter().all(|&u| u));
        // Light drops for good: misread only briefly, then accepted as the new lit level.
        let c = classify(&[60.0, 35.0, 35.0, 35.0, 35.0, 35.0]);
        assert!(!c[c.len() - 1]);
    }

    fn engine(config: Config) -> Engine {
        Engine::with_pipeline(config, "/nonexistent/facegate".into(), Err("test".into()))
    }

    #[test]
    fn password_needed_after_start_until_confirmed() {
        let e = engine(Config::default());
        assert!(e.password_needed("ali").is_some());
        assert_eq!(e.password_confirmed("ali"), Response::Done);
        assert!(e.password_needed("ali").is_none());
        assert!(e.password_needed("bob").is_some(), "per user");

        let mut relaxed = Config::default();
        relaxed.security.password_after_boot = false;
        assert!(engine(relaxed).password_needed("ali").is_none());
    }

    #[test]
    fn password_times_survive_a_daemon_restart() {
        let dir = std::env::temp_dir().join(format!("facegate-pw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("passwords.json");
        let mut e = engine(Config::default());
        e.keep_passwords_in(file.clone());
        e.password_confirmed("ali");
        let mut again = engine(Config::default());
        assert!(again.password_needed("ali").is_some(), "nothing loaded yet");
        again.keep_passwords_in(file);
        assert!(again.password_needed("ali").is_none());
        assert!(again.password_needed("bob").is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn enrolment_prompts_refuse_the_face() {
        let e = engine(Config::default());
        let guard = e.password_only("ali");
        let r = e.authenticate("ali", POLKIT_SERVICE);
        assert!(matches!(r, Response::Unavailable { reason } if reason.contains("password")));
        drop(guard);
        // Without the guard the request goes on (here: no templates).
        assert_eq!(e.authenticate("ali", POLKIT_SERVICE), Response::NotEnrolled);
    }

    #[test]
    fn password_ends_a_lockout() {
        let e = engine(Config::default());
        for _ in 0..e.config.security.lockout_after {
            e.record("ali", false);
        }
        assert!(e.locked_out("ali"));
        e.password_confirmed("ali");
        assert!(!e.locked_out("ali"));
    }

    #[test]
    fn pose_reflects_nose_offset() {
        let frontal = det([(30.0, 40.0), (70.0, 40.0), (50.0, 60.0), (35.0, 80.0), (65.0, 80.0)]);
        let turned = det([(30.0, 40.0), (70.0, 40.0), (60.0, 60.0), (35.0, 80.0), (65.0, 80.0)]);
        let (y0, p0) = pose(&frontal);
        assert!(y0.abs() < 1e-6 && (p0 - 0.5).abs() < 1e-6);
        assert!((pose(&turned).0 - 0.25).abs() < 1e-6);
    }

    #[test]
    fn preview_is_square_and_decodable() {
        let frame = GrayFrame::new(64, 48, vec![100; 64 * 48]).unwrap();
        let p = preview(&frame, None);
        assert_eq!((p.width, p.height), (PREVIEW_SIZE as u32, PREVIEW_SIZE as u32));
        assert_eq!(p.pixels().unwrap().len(), PREVIEW_SIZE * PREVIEW_SIZE);
    }
}
