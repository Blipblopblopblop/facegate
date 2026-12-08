//! The authentication engine: owns the models, the camera and the lockout state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use facegate_camera::SensorKind;
use facegate_camera::capture::Camera;
use facegate_core::config::{CameraPolicy, Config};
use facegate_core::embedding::{Embedding, best_match};
use facegate_core::ipc::{FaceInfo, Response};
use facegate_core::store::{self, FaceTemplate, UserStore};
use facegate_emitter::EmitterConfig;
use facegate_vision::{MODEL_ID, Pipeline};
use tracing::{debug, info, warn};

/// Mean brightness below which a frame counts as "dark" (shutter closed, emitter off).
const DARK_FRAME: f32 = 12.0;
/// Embeddings stored per enrolled face.
const ENROLL_SAMPLES: usize = 8;
/// Use every Nth lit frame during enrolment, so samples span ~3 s of small head movements.
const ENROLL_EVERY: usize = 6;
/// Time allowed for enrolment.
const ENROLL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Default)]
struct Lockout {
    failures: u32,
    until: Option<Instant>,
}

#[derive(Debug)]
pub struct Engine {
    pub config: Config,
    pub state_dir: PathBuf,
    pipeline: Result<Pipeline, String>,
    /// Serialises camera use: one attempt at a time.
    camera: Mutex<()>,
    lockouts: Mutex<HashMap<String, Lockout>>,
}

/// Outcome of scanning frames for a matching face.
enum Scan {
    Matched(f32),
    NoMatch(f32),
    NoFace,
    Dark,
}

impl Engine {
    pub fn new(config: Config, state_dir: PathBuf) -> Self {
        let t = Instant::now();
        let pipeline = Pipeline::load(&config.recognition.model_dir).map_err(|e| e.to_string());
        if config.security.require_liveness {
            warn!(
                "security.require_liveness is set but liveness detection is not implemented yet (M4); see docs/SECURITY_MODEL.md"
            );
        }
        match &pipeline {
            Ok(_) => info!(elapsed = ?t.elapsed(), "models loaded"),
            Err(e) => warn!(error = %e, "models unavailable; face authentication disabled"),
        }
        Self::with_pipeline(config, state_dir, pipeline)
    }

    pub fn with_pipeline(config: Config, state_dir: PathBuf, pipeline: Result<Pipeline, String>) -> Self {
        Self { config, state_dir, pipeline, camera: Mutex::new(()), lockouts: Mutex::new(HashMap::new()) }
    }

    fn pipeline(&self) -> Result<&Pipeline, Response> {
        self.pipeline
            .as_ref()
            .map_err(|e| Response::Unavailable { reason: format!("models unavailable: {e}") })
    }

    /// Choose the capture device according to the configuration.
    fn device(&self) -> Result<PathBuf, Response> {
        if let Some(d) = &self.config.camera.device {
            return Ok(d.clone());
        }
        let cams = facegate_camera::list_system()
            .map_err(|e| Response::Unavailable { reason: format!("listing cameras: {e}") })?;
        let pick = |kind| cams.iter().find(|c| c.kind == kind).map(|c| c.device.clone());
        pick(SensorKind::Infrared)
            .or_else(|| {
                (self.config.camera.policy == CameraPolicy::AllowRgb).then(|| pick(SensorKind::Rgb)).flatten()
            })
            .ok_or_else(|| Response::Unavailable {
                reason: "no suitable camera (IR required by policy)".into(),
            })
    }

    /// Apply every emitter configuration for `device` found in `emitter_dir`.
    fn apply_emitters(&self, device: &Path) {
        if !self.config.camera.enable_emitter {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&self.config.camera.emitter_dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "toml") {
                continue;
            }
            let cfg = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| toml::from_str::<EmitterConfig>(&t).map_err(|e| e.to_string()));
            match cfg {
                Ok(c) if c.device == device => match c.apply() {
                    Ok(()) => debug!(config = %path.display(), "emitter applied"),
                    Err(e) => warn!(config = %path.display(), error = %e, "emitter apply failed"),
                },
                Ok(_) => {}
                Err(e) => warn!(config = %path.display(), error = %e, "bad emitter config"),
            }
        }
    }

    fn open_camera(&self) -> Result<Camera, Response> {
        let device = self.device()?;
        self.apply_emitters(&device);
        let mut cam = Camera::open(&device)
            .map_err(|e| Response::Unavailable { reason: format!("{}: {e}", device.display()) })?;
        for _ in 0..self.config.camera.warmup_frames {
            cam.frame().map_err(|e| Response::Unavailable { reason: format!("capture: {e}") })?;
        }
        Ok(cam)
    }

    fn scan(
        &self,
        pipeline: &Pipeline,
        templates: &[Embedding],
        deadline: Instant,
    ) -> Result<Scan, Response> {
        let mut cam = self.open_camera()?;
        let rec = &self.config.recognition;
        let (mut streak, mut best, mut saw_face, mut lit) = (0u32, f32::MIN, false, false);
        while Instant::now() < deadline {
            let frame = cam.frame().map_err(|e| Response::Unavailable { reason: format!("capture: {e}") })?;
            if frame.mean() < DARK_FRAME {
                continue;
            }
            lit = true;
            let sample =
                pipeline.process(&frame).map_err(|e| Response::Unavailable { reason: e.to_string() })?;
            let Some(sample) = sample else {
                streak = 0;
                continue;
            };
            saw_face = true;
            let sim = best_match(&sample.embedding, templates)
                .map_err(|e| Response::Unavailable { reason: e.to_string() })?
                .map_or(f32::MIN, |m| m.similarity);
            best = best.max(sim);
            debug!(similarity = sim, score = sample.detection.score, "frame");
            if sim >= rec.threshold {
                streak += 1;
                if streak >= rec.required_matches {
                    return Ok(Scan::Matched(sim));
                }
            } else {
                streak = 0;
            }
        }
        Ok(if saw_face {
            Scan::NoMatch(best)
        } else if lit {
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

    pub fn authenticate(&self, user: &str, service: &str) -> Response {
        if !self.config.core.enabled {
            return Response::Unavailable { reason: "face authentication is disabled".into() };
        }
        if self.locked_out(user) {
            return Response::Unavailable { reason: "too many failed attempts; try again later".into() };
        }
        let store = match store::load(&self.state_dir, user) {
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
        let pipeline = match self.pipeline() {
            Ok(p) => p,
            Err(r) => return r,
        };
        let _camera = self.camera.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + Duration::from_secs(u64::from(self.config.core.timeout_secs));
        let response = match self.scan(pipeline, &templates, deadline) {
            Ok(Scan::Matched(similarity)) => {
                self.record(user, true);
                Response::Success { similarity }
            }
            Ok(Scan::NoMatch(best)) => {
                self.record(user, false);
                Response::Failure { reason: format!("face not recognised (best similarity {best:.2})") }
            }
            Ok(Scan::NoFace) => Response::Unavailable { reason: "no face detected".into() },
            Ok(Scan::Dark) => Response::Unavailable {
                reason: "camera image is dark: privacy shutter closed or IR emitter off".into(),
            },
            Err(r) => r,
        };
        info!(user, service, result = ?response, "authentication");
        response
    }

    pub fn enroll(&self, user: &str, label: &str) -> Response {
        let pipeline = match self.pipeline() {
            Ok(p) => p,
            Err(r) => return r,
        };
        let mut store = match store::load(&self.state_dir, user) {
            Ok(Some(s)) if s.model_id == MODEL_ID => s,
            Ok(_) => UserStore::new(MODEL_ID),
            Err(e) => return Response::Error { reason: e.to_string() },
        };
        let _camera = self.camera.lock().unwrap_or_else(|e| e.into_inner());
        let mut cam = match self.open_camera() {
            Ok(c) => c,
            Err(r) => return r,
        };
        let deadline = Instant::now() + ENROLL_TIMEOUT;
        let (mut samples, mut dark): (Vec<Embedding>, usize) = (Vec::new(), 0);
        let (mut frame_no, mut lit) = (0usize, 0usize);
        while samples.len() < ENROLL_SAMPLES && Instant::now() < deadline {
            let frame = match cam.frame() {
                Ok(f) => f,
                Err(e) => return Response::Error { reason: format!("capture: {e}") },
            };
            frame_no += 1;
            if frame.mean() < DARK_FRAME {
                dark += 1;
                continue;
            }
            // Spread samples over time to capture small pose changes.
            lit += 1;
            if lit % ENROLL_EVERY != 0 {
                continue;
            }
            match pipeline.process(&frame) {
                Ok(Some(s)) if s.detection.score >= 0.8 => samples.push(s.embedding),
                Ok(_) => {}
                Err(e) => return Response::Error { reason: e.to_string() },
            }
        }
        if samples.len() < ENROLL_SAMPLES {
            let reason = if dark > frame_no / 2 {
                "camera image is dark: open the privacy shutter / configure the IR emitter".to_owned()
            } else {
                format!(
                    "only {} of {ENROLL_SAMPLES} good face samples captured; look at the camera",
                    samples.len()
                )
            };
            return Response::Error { reason };
        }
        let id = store.faces.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let count = samples.len();
        store.faces.push(FaceTemplate {
            id,
            label: label.to_owned(),
            created: store::now(),
            embeddings: samples,
        });
        match store::save(&self.state_dir, user, &store) {
            Ok(()) => {
                info!(user, id, "face enrolled");
                Response::Enrolled { id, samples: count }
            }
            Err(e) => Response::Error { reason: e.to_string() },
        }
    }

    pub fn list(&self, user: &str) -> Response {
        match store::load(&self.state_dir, user) {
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
            Some(id) => match store::load(&self.state_dir, user) {
                Ok(Some(mut s)) => {
                    let before = s.faces.len();
                    s.faces.retain(|f| f.id != id);
                    let removed = before - s.faces.len();
                    if s.faces.is_empty() {
                        store::delete(&self.state_dir, user).map(|_| removed)
                    } else {
                        store::save(&self.state_dir, user, &s).map(|()| removed)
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
