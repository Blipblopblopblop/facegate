//! `FaceUnlockBackend`: the QObject the QML UI binds to.
//!
//! Every daemon call runs on a worker thread; results are queued back onto the
//! Qt thread with [`cxx_qt::CxxQtThread`] and published as properties.

use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use facegate_core::ipc::{self, FaceInfo, Preview, Request, Response};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;

        include!("helpers.h");
        fn set_desktop_file_name(name: &QString);
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, service_ok)]
        #[qproperty(QString, status_text)]
        #[qproperty(bool, loaded)]
        #[qproperty(QString, faces_json)]
        #[qproperty(QString, services_json)]
        #[qproperty(bool, enrolling)]
        #[qproperty(i32, enroll_done)]
        #[qproperty(i32, enroll_needed)]
        #[qproperty(QString, enroll_hint)]
        #[qproperty(QString, preview)]
        #[qproperty(bool, finished)]
        #[qproperty(bool, enroll_ok)]
        #[qproperty(QString, enroll_message)]
        #[qproperty(bool, testing)]
        #[qproperty(bool, test_ok)]
        #[qproperty(QString, test_message)]
        #[qproperty(bool, pam_busy)]
        #[qproperty(QString, pam_error)]
        type FaceUnlockBackend = super::BackendRust;

        /// Reload daemon status, enrolled faces and login services.
        #[qinvokable]
        fn refresh(self: Pin<&mut FaceUnlockBackend>);
        /// Start guided enrolment (asks for the user's password through polkit).
        #[qinvokable]
        fn start_enroll(self: Pin<&mut FaceUnlockBackend>);
        #[qinvokable]
        fn cancel_enroll(self: Pin<&mut FaceUnlockBackend>);
        /// Leave the finished screen.
        #[qinvokable]
        fn acknowledge(self: Pin<&mut FaceUnlockBackend>);
        #[qinvokable]
        fn start_test(self: Pin<&mut FaceUnlockBackend>);
        /// Remove one face, or all of them with `id < 0`.
        #[qinvokable]
        fn remove_face(self: Pin<&mut FaceUnlockBackend>, id: i32);
        /// Turn face unlock on or off for a PAM service (asks for an admin password).
        #[qinvokable]
        fn set_service(self: Pin<&mut FaceUnlockBackend>, service: &QString, enabled: bool);
    }

    impl cxx_qt::Threading for FaceUnlockBackend {}
}

const PAM_MARK: &str = "# added by facegate";
const PREVIEW_SAMPLES: i32 = 8;

/// Login services the app can switch, with friendly names and descriptions.
const SERVICES: [(&str, &str, &str); 5] = [
    ("kde", "Lock screen", "Unlocks as soon as it sees you after Meta+L, suspend or idle"),
    ("plasmalogin", "Login screen", "Plasma Login Manager"),
    ("sddm", "Login screen", "SDDM"),
    ("polkit-1", "System prompts", "Administrator dialogs in apps and System Settings"),
    ("sudo", "Administrator commands", "sudo in a terminal"),
];

/// Extra PAM services switched together with one in [`SERVICES`].
fn companions(service: &str) -> &'static [&'static str] {
    // The lock screen's hands-free "Face" method is a stack of its own.
    if service == "kde" { &["kde-face"] } else { &[] }
}

/// Whether a PAM file uses the face. Our other lines (password report, wallet)
/// carry a "(…)" suffix after the mark and do not count.
fn uses_face(text: &str) -> bool {
    let other = format!("{PAM_MARK} (");
    text.lines().any(|l| l.contains(PAM_MARK) && !l.contains(&other))
}

/// Make the KDE lock screen offer, and start with, its "Face" method.
fn set_lock_screen_face(enabled: bool) -> Result<(), String> {
    let run = |args: &[&str]| match std::process::Command::new("kwriteconfig6").args(args).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("kwriteconfig6 failed ({s})")),
        Err(e) => Err(format!("Cannot run kwriteconfig6: {e}")),
    };
    let on = if enabled { "true" } else { "false" };
    run(&["--file", "kscreenlockerrc", "--group", "Authenticators", "--key", "Face", "--type", "bool", on])?;
    // The method last used is kept in the state file; start with Face (or back to the password).
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/state")))
        .ok_or("no home directory")?
        .join("kscreenlockerrc");
    let state = state.to_string_lossy();
    let method = if enabled { "Face" } else { "Regular" };
    run(&["--file", &state, "--group", "Greeter", "--key", "Authenticator", method])
}

pub struct BackendRust {
    service_ok: bool,
    status_text: QString,
    loaded: bool,
    faces_json: QString,
    services_json: QString,
    enrolling: bool,
    enroll_done: i32,
    enroll_needed: i32,
    enroll_hint: QString,
    preview: QString,
    finished: bool,
    enroll_ok: bool,
    enroll_message: QString,
    testing: bool,
    test_ok: bool,
    test_message: QString,
    pam_busy: bool,
    pam_error: QString,
    cancel: Arc<AtomicBool>,
}

impl Default for BackendRust {
    fn default() -> Self {
        Self {
            service_ok: false,
            status_text: QString::default(),
            loaded: false,
            faces_json: QString::from("[]"),
            services_json: QString::from("[]"),
            enrolling: false,
            enroll_done: 0,
            enroll_needed: PREVIEW_SAMPLES,
            enroll_hint: QString::default(),
            preview: QString::default(),
            finished: false,
            enroll_ok: false,
            enroll_message: QString::default(),
            testing: false,
            test_ok: false,
            test_message: QString::default(),
            pam_busy: false,
            pam_error: QString::default(),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn socket() -> &'static Path {
    Path::new(ipc::DEFAULT_SOCKET)
}

fn user() -> String {
    std::env::var("USER").unwrap_or_default()
}

/// Minimal JSON string escaping for the lists handed to QML.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn faces_to_json(faces: &[FaceInfo]) -> String {
    let items: Vec<String> = faces
        .iter()
        .map(|f| {
            format!(
                r#"{{"id":{},"label":{},"created":{},"samples":{}}}"#,
                f.id,
                json_str(&f.label),
                f.created,
                f.samples
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn services_to_json() -> String {
    let items: Vec<String> = SERVICES
        .iter()
        .filter(|(svc, ..)| {
            Path::new("/etc/pam.d").join(svc).exists() || Path::new("/usr/lib/pam.d").join(svc).exists()
        })
        .map(|(svc, name, desc)| {
            let on = std::fs::read_to_string(Path::new("/etc/pam.d").join(svc)).is_ok_and(|t| uses_face(&t));
            format!(
                r#"{{"id":{},"name":{},"description":{},"enabled":{on}}}"#,
                json_str(svc),
                json_str(name),
                json_str(desc)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// Grayscale preview → `data:` URL that a QML `Image` can show.
fn preview_url(p: &Preview) -> Option<String> {
    use base64::Engine as _;
    let pixels = p.pixels()?;
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, p.width, p.height);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(&pixels).ok()?;
    }
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

fn reason(r: Response) -> String {
    match r {
        Response::Failure { reason }
        | Response::Unavailable { reason }
        | Response::Denied { reason }
        | Response::Error { reason } => reason,
        Response::NotEnrolled => "No face is set up yet.".into(),
        other => format!("Unexpected reply: {other:?}"),
    }
}

/// Capitalise the first letter of a daemon message for display.
fn sentence(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

impl qobject::FaceUnlockBackend {
    fn refresh(self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let (ok, status) = match ipc::call(socket(), &Request::Ping, Duration::from_secs(2)) {
                Ok(Response::Pong { version, .. }) => (true, format!("Facegate {version}")),
                Ok(other) => (false, reason(other)),
                Err(_) => (false, "The Facegate service is not running.".to_owned()),
            };
            let faces = match ipc::call(socket(), &Request::List { user: user() }, Duration::from_secs(2)) {
                Ok(Response::Faces { faces }) => faces_to_json(&faces),
                _ => "[]".to_owned(),
            };
            let services = services_to_json();
            let _ = thread.queue(move |mut o| {
                o.as_mut().set_service_ok(ok);
                o.as_mut().set_status_text(QString::from(&status));
                o.as_mut().set_faces_json(QString::from(&faces));
                o.as_mut().set_services_json(QString::from(&services));
                o.as_mut().set_loaded(true);
            });
        });
    }

    fn start_enroll(mut self: Pin<&mut Self>) {
        if *self.enrolling() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().cancel = Arc::clone(&cancel);
        self.as_mut().set_finished(false);
        self.as_mut().set_enroll_done(0);
        self.as_mut().set_enroll_needed(PREVIEW_SAMPLES);
        self.as_mut().set_preview(QString::default());
        self.as_mut().set_enroll_hint(QString::from("Confirm your password to continue"));
        self.as_mut().set_enrolling(true);
        let faces = self.faces_json().to_string();
        let label = if faces.trim() == "[]" {
            "Default".to_owned()
        } else {
            format!("Appearance {}", faces.matches("\"id\"").count() + 1)
        };
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let req = Request::Enroll { user: user(), label, preview: true };
            let mut last_preview = Instant::now() - Duration::from_secs(1);
            let result = ipc::call_stream(socket(), &req, Duration::from_secs(120), |p| {
                if let Response::Progress { done, needed, hint, preview } = p {
                    // Keep the UI fluid: at most ~20 preview updates per second.
                    let url = (last_preview.elapsed() >= Duration::from_millis(50))
                        .then(|| preview.as_ref().and_then(preview_url))
                        .flatten();
                    if url.is_some() {
                        last_preview = Instant::now();
                    }
                    let (done, needed, hint) = (*done as i32, *needed as i32, hint.clone());
                    let _ = thread.queue(move |mut o| {
                        o.as_mut().set_enroll_done(done);
                        o.as_mut().set_enroll_needed(needed);
                        o.as_mut().set_enroll_hint(QString::from(&hint));
                        if let Some(url) = url {
                            o.as_mut().set_preview(QString::from(&url));
                        }
                    });
                }
                !cancel.load(Ordering::SeqCst)
            });
            let (ok, message) = match result {
                Ok(Response::Enrolled { .. }) => (true, "Face Unlock is ready".to_owned()),
                Ok(other) => (false, sentence(&reason(other))),
                Err(_) if cancel.load(Ordering::SeqCst) => (false, "Setup was cancelled".to_owned()),
                Err(e) => (false, sentence(&e.to_string())),
            };
            let _ = thread.queue(move |mut o| {
                o.as_mut().set_enroll_ok(ok);
                o.as_mut().set_enroll_message(QString::from(&message));
                o.as_mut().set_enrolling(false);
                o.as_mut().set_finished(true);
                o.as_mut().refresh();
            });
        });
    }

    fn cancel_enroll(self: Pin<&mut Self>) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn acknowledge(self: Pin<&mut Self>) {
        self.set_finished(false);
    }

    fn start_test(mut self: Pin<&mut Self>) {
        if *self.testing() {
            return;
        }
        self.as_mut().set_test_message(QString::default());
        self.as_mut().set_testing(true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let started = Instant::now();
            let req = Request::Authenticate { user: user(), service: "facegate-settings".into() };
            let (ok, message) = match ipc::call(socket(), &req, Duration::from_secs(15)) {
                Ok(Response::Success { .. }) => {
                    (true, format!("Recognized you in {:.1} seconds", started.elapsed().as_secs_f32()))
                }
                Ok(other) => (false, sentence(&reason(other))),
                Err(e) => (false, sentence(&e.to_string())),
            };
            let _ = thread.queue(move |mut o| {
                o.as_mut().set_test_ok(ok);
                o.as_mut().set_test_message(QString::from(&message));
                o.as_mut().set_testing(false);
            });
        });
    }

    fn remove_face(self: Pin<&mut Self>, id: i32) {
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let id = u32::try_from(id).ok();
            let _ = ipc::call(socket(), &Request::Remove { user: user(), id }, Duration::from_secs(5));
            let _ = thread.queue(|o| o.refresh());
        });
    }

    fn set_service(mut self: Pin<&mut Self>, service: &QString, enabled: bool) {
        let service = service.to_string();
        if !SERVICES.iter().any(|(s, ..)| *s == service) {
            return;
        }
        self.as_mut().set_pam_error(QString::default());
        self.as_mut().set_pam_busy(true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let verb = if enabled { "enable" } else { "disable" };
            let mut args = vec!["/usr/bin/facegate-pam", verb, service.as_str()];
            args.extend_from_slice(companions(&service));
            let error = match std::process::Command::new("pkexec").args(&args).output() {
                Ok(o) if o.status.success() => {
                    if service == "kde" {
                        set_lock_screen_face(enabled).err().unwrap_or_default()
                    } else {
                        String::new()
                    }
                }
                // 126: the user dismissed the authentication dialog.
                Ok(o) if o.status.code() == Some(126) => String::new(),
                Ok(o) => sentence(String::from_utf8_lossy(&o.stderr).trim()),
                Err(e) => format!("Cannot run pkexec: {e}"),
            };
            let services = services_to_json();
            let _ = thread.queue(move |mut o| {
                o.as_mut().set_pam_error(QString::from(&error));
                o.as_mut().set_services_json(QString::from(&services));
                o.as_mut().set_pam_busy(false);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escaping() {
        assert_eq!(json_str("a\"b\\c\n"), r#""a\"b\\c\u000a""#);
        let j = faces_to_json(&[FaceInfo { id: 1, label: "x".into(), created: 5, samples: 8 }]);
        assert_eq!(j, r#"[{"id":1,"label":"x","created":5,"samples":8}]"#);
    }

    #[test]
    fn report_lines_do_not_count_as_enabled() {
        assert!(uses_face("-auth sufficient pam_facegate.so   # added by facegate\n"));
        assert!(!uses_face(
            "-auth optional pam_facegate.so report_only   # added by facegate (password report)\n"
        ));
        assert!(!uses_face("-session optional pam_facegate.so kwallet   # added by facegate (wallet)\n"));
        assert_eq!(companions("kde"), ["kde-face"]);
    }

    #[test]
    fn preview_png() {
        let p = Preview::encode(2, 2, &[0, 64, 128, 255]);
        assert!(preview_url(&p).unwrap().starts_with("data:image/png;base64,iVBOR"));
    }
}
