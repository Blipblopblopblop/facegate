//! `facegate-overlay`: shows what Facegate is doing on screen.
//!
//! A small session agent. It follows `facegated`'s event stream and draws
//! a Face ID style indicator at the top of the screen while a face is being
//! scanned (sudo, polkit, the login screen ...), and a progress panel while a
//! face is enrolled from a client without its own UI (`facegate enroll`).
//!
//! The windows are Wayland layer-shell overlays that never take focus or
//! input. It runs as a systemd user service both in desktop sessions and in
//! the Plasma Login Manager greeter session.

mod bridge;

use cxx_qt_lib::{QGuiApplication, QString, QUrl};

fn main() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        eprintln!("facegate-overlay: needs a Wayland session (WAYLAND_DISPLAY is not set)");
        std::process::exit(0);
    }
    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
        app.as_mut().set_application_name(&QString::from("facegate-overlay"));
        app.as_mut().set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
        app.as_mut().set_organization_domain(&QString::from("io.github.blipblopblopblop"));
    }
    bridge::qobject::set_desktop_file_name(&QString::from("io.github.blipblopblopblop.facegate.overlay"));
    let mut engine = cxx_qt_lib::QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/io/github/facegate/overlay/qml/Main.qml"));
    }
    if let Some(app) = app.as_mut() {
        std::process::exit(app.exec());
    }
}
