//! `OverlayBackend`: follows the daemon's event stream (`watch`) on a worker
//! thread and publishes what the overlay should show as Qt properties.

use std::path::Path;
use std::pin::Pin;
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use facegate_core::ipc::{self, Event, Outcome, Preview};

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
        /// "" (hidden), "scanning", "face", "success", "failure" or "unavailable".
        #[qproperty(QString, auth_state)]
        #[qproperty(QString, auth_message)]
        /// Bumped at every new attempt so the UI can restart its animations.
        #[qproperty(i32, auth_serial)]
        /// "" (hidden), "running" or "finished".
        #[qproperty(QString, enroll_state)]
        #[qproperty(i32, enroll_done)]
        #[qproperty(i32, enroll_needed)]
        #[qproperty(QString, enroll_hint)]
        #[qproperty(QString, preview)]
        #[qproperty(bool, enroll_ok)]
        #[qproperty(QString, enroll_message)]
        type OverlayBackend = super::OverlayRust;

        /// Connect to the daemon and follow its events (call once).
        #[qinvokable]
        fn start(self: Pin<&mut OverlayBackend>);
        /// Hide the authentication indicator (after its closing animation).
        #[qinvokable]
        fn dismiss_auth(self: Pin<&mut OverlayBackend>, serial: i32);
        /// Hide the enrolment panel.
        #[qinvokable]
        fn dismiss_enroll(self: Pin<&mut OverlayBackend>);
    }

    impl cxx_qt::Threading for OverlayBackend {}
}

/// Slowest reconnect interval when the daemon is down.
const MAX_BACKOFF: Duration = Duration::from_secs(10);
/// Most preview frames per second handed to QML.
const PREVIEW_INTERVAL: Duration = Duration::from_millis(50);

pub struct OverlayRust {
    auth_state: QString,
    auth_message: QString,
    auth_serial: i32,
    enroll_state: QString,
    enroll_done: i32,
    enroll_needed: i32,
    enroll_hint: QString,
    preview: QString,
    enroll_ok: bool,
    enroll_message: QString,
    started: bool,
    /// The running enrolment is drawn by its own client (settings app).
    enroll_hidden: bool,
}

impl Default for OverlayRust {
    fn default() -> Self {
        Self {
            auth_state: QString::default(),
            auth_message: QString::default(),
            auth_serial: 0,
            enroll_state: QString::default(),
            enroll_done: 0,
            enroll_needed: 8,
            enroll_hint: QString::default(),
            preview: QString::default(),
            enroll_ok: false,
            enroll_message: QString::default(),
            started: false,
            enroll_hidden: false,
        }
    }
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

/// Capitalise the first letter of a daemon message for display.
fn sentence(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// What the authentication indicator shows for an outcome.
fn outcome_state(o: Outcome) -> &'static str {
    match o {
        Outcome::Success => "success",
        Outcome::Failure => "failure",
        Outcome::Unavailable => "unavailable",
    }
}

impl qobject::OverlayBackend {
    fn start(mut self: Pin<&mut Self>) {
        if self.started {
            return;
        }
        self.as_mut().rust_mut().started = true;
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            // FACEGATE_SOCKET: for development against a test daemon.
            let socket = std::env::var_os("FACEGATE_SOCKET")
                .map_or_else(|| Path::new(ipc::DEFAULT_SOCKET).to_path_buf(), Into::into);
            let socket = socket.as_path();
            let mut backoff = Duration::from_millis(500);
            loop {
                let mut last_preview = Instant::now() - PREVIEW_INTERVAL;
                let connected_at = Instant::now();
                let _ = ipc::watch(socket, |event| {
                    // Decode previews here, off the GUI thread, and at a bounded rate.
                    let url = match &event {
                        Event::EnrollProgress { preview: Some(p), .. }
                            if last_preview.elapsed() >= PREVIEW_INTERVAL =>
                        {
                            last_preview = Instant::now();
                            preview_url(p)
                        }
                        _ => None,
                    };
                    thread.queue(move |o| o.apply(event, url)).is_ok()
                });
                // Daemon gone (restart, stop): clear the screen and retry.
                let _ = thread.queue(|mut o| {
                    o.as_mut().set_auth_state(QString::default());
                    if o.enroll_state().to_string() == "running" {
                        o.as_mut().set_enroll_state(QString::default());
                    }
                });
                // A connection that lasted was healthy: retry quickly next time.
                if connected_at.elapsed() > MAX_BACKOFF * 3 {
                    backoff = Duration::from_millis(500);
                }
                std::thread::sleep(backoff);
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        });
    }

    fn apply(mut self: Pin<&mut Self>, event: Event, preview: Option<String>) {
        match event {
            Event::AuthStarted { .. } => {
                let serial = self.auth_serial().wrapping_add(1);
                self.as_mut().set_auth_serial(serial);
                self.as_mut().set_auth_message(QString::from("Looking for you…"));
                self.as_mut().set_auth_state(QString::from("scanning"));
            }
            Event::AuthFace { found, .. } => {
                let state = self.auth_state().to_string();
                if state == "scanning" || state == "face" {
                    let (s, m) =
                        if found { ("face", "Hold still…") } else { ("scanning", "Looking for you…") };
                    self.as_mut().set_auth_message(QString::from(m));
                    self.as_mut().set_auth_state(QString::from(s));
                }
            }
            Event::AuthFinished { outcome, message, .. } => {
                if !self.auth_state().is_empty() {
                    self.as_mut().set_auth_message(QString::from(&sentence(&message)));
                    self.as_mut().set_auth_state(QString::from(outcome_state(outcome)));
                }
            }
            Event::EnrollStarted { client_ui, .. } => {
                self.as_mut().rust_mut().enroll_hidden = client_ui;
                if client_ui {
                    return;
                }
                self.as_mut().set_enroll_done(0);
                self.as_mut().set_enroll_needed(8);
                self.as_mut().set_enroll_hint(QString::from("Starting the camera…"));
                self.as_mut().set_preview(QString::default());
                self.as_mut().set_enroll_state(QString::from("running"));
            }
            Event::EnrollProgress { done, needed, hint, .. } => {
                if self.enroll_hidden || self.enroll_state().is_empty() {
                    return;
                }
                self.as_mut().set_enroll_done(i32::try_from(done).unwrap_or(i32::MAX));
                self.as_mut().set_enroll_needed(i32::try_from(needed).unwrap_or(i32::MAX));
                self.as_mut().set_enroll_hint(QString::from(&hint));
                if let Some(url) = preview {
                    self.as_mut().set_preview(QString::from(&url));
                }
            }
            Event::EnrollFinished { ok, message, .. } => {
                if self.enroll_hidden || self.enroll_state().is_empty() {
                    return;
                }
                let message = if ok { "Face Unlock is ready".to_owned() } else { sentence(&message) };
                self.as_mut().set_enroll_ok(ok);
                self.as_mut().set_enroll_message(QString::from(&message));
                if ok {
                    let needed = *self.enroll_needed();
                    self.as_mut().set_enroll_done(needed);
                }
                self.as_mut().set_enroll_state(QString::from("finished"));
            }
            Event::Keepalive => {}
        }
    }

    fn dismiss_auth(self: Pin<&mut Self>, serial: i32) {
        // A new attempt may have started while the old one faded out.
        if serial == *self.auth_serial() {
            self.set_auth_state(QString::default());
        }
    }

    fn dismiss_enroll(self: Pin<&mut Self>) {
        if self.enroll_state().to_string() == "finished" {
            self.set_enroll_state(QString::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_png() {
        let p = Preview::encode(2, 2, &[0, 64, 128, 255]);
        assert!(preview_url(&p).unwrap().starts_with("data:image/png;base64,iVBOR"));
    }

    #[test]
    fn messages_read_as_sentences() {
        assert_eq!(sentence("not recognised"), "Not recognised");
        assert_eq!(outcome_state(Outcome::Failure), "failure");
    }
}
