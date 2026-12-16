//! "Face Unlock": native KDE (Kirigami) setup app for Facegate.
//!
//! The UI is QML (`qml/`); [`bridge`] exposes a `FaceUnlockBackend` QObject
//! that talks to `facegated` over its socket on worker threads.

mod bridge;

use cxx_qt_lib::{QString, QUrl};
use cxx_qt_lib_extras::QApplication;

fn main() {
    // Native look (Breeze) when the KDE desktop style is installed and nothing else was chosen.
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        // SAFETY: called before any other thread exists.
        unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop") };
    }
    let mut app = QApplication::new();
    if let Some(mut app) = app.as_mut() {
        app.as_mut().set_application_name(&QString::from("facegate-settings"));
        app.as_mut().set_application_display_name(&QString::from("Face Unlock"));
        app.as_mut().set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
        app.as_mut().set_organization_domain(&QString::from("io.github.blipblopblopblop"));
    }
    bridge::qobject::set_desktop_file_name(&QString::from("io.github.blipblopblopblop.facegate.settings"));
    let mut engine = cxx_qt_lib::QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/io/github/facegate/qml/Main.qml"));
    }
    if let Some(app) = app.as_mut() {
        std::process::exit(app.exec());
    }
}
