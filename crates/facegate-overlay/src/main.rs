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

/// The compositor's socket name: `WAYLAND_DISPLAY`, or else the first
/// `wayland-N` socket in `XDG_RUNTIME_DIR`. The Plasma Login Manager's KWin
/// does not put `WAYLAND_DISPLAY` in the user manager's environment, so in the
/// login screen session the socket has to be found.
fn find_display(runtime: &std::path::Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(runtime)
        .ok()?
        .filter_map(|e| {
            use std::os::unix::fs::FileTypeExt as _;
            let e = e.ok()?;
            let name = e.file_name().into_string().ok()?;
            let numbered = name
                .strip_prefix("wayland-")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            (numbered && e.file_type().ok()?.is_socket()).then_some(name)
        })
        .collect();
    names.sort_by_key(|n| n["wayland-".len()..].parse::<u32>().unwrap_or(u32::MAX));
    names.into_iter().next()
}

fn main() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
        // The compositor may still be starting: wait up to 10 s for its socket.
        let display = runtime.and_then(|dir| {
            (0..50).find_map(|_| {
                find_display(&dir).or_else(|| {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    None
                })
            })
        });
        let Some(display) = display else {
            eprintln!("facegate-overlay: needs a Wayland session (no WAYLAND_DISPLAY, no wayland socket)");
            std::process::exit(0);
        };
        // SAFETY: still single-threaded; nothing else reads the environment yet.
        unsafe { std::env::set_var("WAYLAND_DISPLAY", &display) };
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

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_lowest_wayland_socket() {
        let dir = std::env::temp_dir().join(format!("facegate-overlay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::find_display(&dir), None);
        std::fs::write(dir.join("wayland-0.lock"), b"").unwrap();
        std::fs::write(dir.join("wayland-0"), b"").unwrap(); // a file, not a socket
        assert_eq!(super::find_display(&dir), None);
        let _a = std::os::unix::net::UnixListener::bind(dir.join("wayland-1")).unwrap();
        let _b = std::os::unix::net::UnixListener::bind(dir.join("wayland-10")).unwrap();
        let _c = std::os::unix::net::UnixListener::bind(dir.join("wayland-abc")).unwrap();
        assert_eq!(super::find_display(&dir).as_deref(), Some("wayland-1"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
