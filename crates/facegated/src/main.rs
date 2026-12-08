//! `facegated`: the Facegate system daemon.
//!
//! Runs as a hardened systemd service, owns the camera and the template
//! store, and answers requests from the PAM module and CLI over a Unix socket.
//! Keeping the heavy work here keeps the PAM module (which runs inside
//! `sudo`, `login`, display managers and screen lockers) tiny.

mod engine;
mod peer;

use std::io::{BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use engine::Engine;
use facegate_core::config::Config;
use facegate_core::ipc::{self, Request, Response};
use facegate_core::store;
use tracing::{debug, info, warn};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Configuration file.
    #[arg(long, default_value = facegate_core::DEFAULT_CONFIG_PATH)]
    config: PathBuf,
    /// Socket to listen on.
    #[arg(long, default_value = ipc::DEFAULT_SOCKET)]
    socket: PathBuf,
    /// Directory holding enrolled templates.
    #[arg(long, default_value = facegate_core::DEFAULT_STATE_DIR)]
    state_dir: PathBuf,
}

#[derive(Debug)]
struct Daemon {
    engine: Engine,
}

/// Who may make a request about `user`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    /// Only root.
    Root,
    /// Root or the user themself.
    RootOrSelf,
}

impl Daemon {
    fn check(&self, user: &str, peer_uid: u32, access: Access) -> Result<(), Response> {
        store::validate_user(user).map_err(|e| Response::Denied { reason: e.to_string() })?;
        if peer_uid == 0 {
            return Ok(());
        }
        // Root (sudo, login, display managers) may ask about anyone; everyone
        // else (screen lockers, the CLI) only about themselves.
        if access == Access::RootOrSelf && peer::username(peer_uid).as_deref() == Some(user) {
            return Ok(());
        }
        warn!(peer_uid, user, ?access, "request denied");
        Err(Response::Denied {
            reason: match access {
                Access::Root => "this request needs root (use sudo)".into(),
                Access::RootOrSelf => "caller may only act on its own account".into(),
            },
        })
    }

    fn handle(&self, request: Request, peer_uid: u32) -> Response {
        let (user, access) = match &request {
            Request::Ping => {
                return Response::Pong {
                    protocol: ipc::PROTOCOL_VERSION,
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                };
            }
            Request::Enroll { user, .. } => (user, Access::Root),
            Request::Authenticate { user, .. } | Request::Remove { user, .. } | Request::List { user } => {
                (user, Access::RootOrSelf)
            }
        };
        if let Err(r) = self.check(user, peer_uid, access) {
            return r;
        }
        match &request {
            Request::Ping => unreachable!("handled above"),
            Request::Authenticate { user, service } => self.engine.authenticate(user, service),
            Request::Enroll { user, label } => self.engine.enroll(user, label),
            Request::Remove { user, id } => self.engine.remove(user, *id),
            Request::List { user } => self.engine.list(user),
        }
    }

    fn serve(&self, stream: UnixStream) -> anyhow::Result<()> {
        let uid = peer::uid(&stream).context("SO_PEERCRED")?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let request: Request = ipc::read_message(&mut BufReader::new(&stream))?;
        debug!(uid, ?request, "request");
        let response = self.handle(request, uid);
        debug!(uid, ?response, "response");
        let mut line = serde_json::to_string(&response)?;
        line.push('\n');
        (&stream).write_all(line.as_bytes())?;
        Ok(())
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("FACEGATE_LOG").unwrap_or_else(|_| "info".into()),
        )
        .without_time()
        // journald adds its own timestamps and does not render colours.
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_writer(std::io::stderr)
        .init();

    let args = Args::parse();
    let config = Config::load(&args.config)?;
    let daemon = Arc::new(Daemon { engine: Engine::new(config, args.state_dir) });

    if args.socket.exists() {
        std::fs::remove_file(&args.socket).context("removing stale socket")?;
    }
    let listener =
        UnixListener::bind(&args.socket).with_context(|| format!("binding {}", args.socket.display()))?;
    // Everyone may connect; authorisation happens per request via SO_PEERCRED.
    std::fs::set_permissions(&args.socket, std::fs::Permissions::from_mode(0o666))?;
    info!(socket = %args.socket.display(), "facegated listening");

    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                warn!(error = %e, "accept failed");
                continue;
            }
        };
        let daemon = Arc::clone(&daemon);
        std::thread::spawn(move || {
            if let Err(e) = daemon.serve(stream) {
                warn!(error = %e, "connection failed");
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Daemon {
        Daemon {
            engine: Engine::with_pipeline(
                Config::default(),
                "/nonexistent/facegate".into(),
                Err("test".into()),
            ),
        }
    }

    #[test]
    fn ping() {
        assert!(matches!(daemon().handle(Request::Ping, 1000), Response::Pong { protocol: 1, .. }));
    }

    #[test]
    fn root_gets_not_enrolled_for_unknown_user() {
        let r = daemon().handle(Request::Authenticate { user: "nobody".into(), service: "sudo".into() }, 0);
        assert_eq!(r, Response::NotEnrolled);
    }

    #[test]
    fn bad_user_name_is_denied() {
        let r = daemon().handle(Request::Authenticate { user: "../x".into(), service: "sudo".into() }, 0);
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn enroll_needs_root() {
        let r = daemon().handle(Request::Enroll { user: "root".into(), label: "x".into() }, 1000);
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn other_users_are_denied() {
        let r = daemon().handle(Request::List { user: "root".into() }, 65534);
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn disabled_is_unavailable() {
        let mut d = daemon();
        d.engine.config.core.enabled = false;
        let r = d.handle(Request::Authenticate { user: "nobody".into(), service: "sudo".into() }, 0);
        assert!(matches!(r, Response::Unavailable { .. }));
    }
}
