//! `facegated`: the Facegate system daemon.
//!
//! Runs as a hardened systemd service, owns the camera and the template
//! store, and answers requests from the PAM module and CLI over a Unix socket.
//! Keeping the heavy work here keeps the PAM module (which runs inside
//! `sudo`, `login`, display managers and screen lockers) tiny.

mod peer;

use std::io::{BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use facegate_core::config::Config;
use facegate_core::ipc::{self, Request, Response};
use facegate_core::store;
use tracing::{info, warn};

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
    config: Config,
    state_dir: PathBuf,
}

impl Daemon {
    fn handle(&self, request: Request, peer_uid: u32) -> Response {
        match request {
            Request::Ping => Response::Pong {
                protocol: ipc::PROTOCOL_VERSION,
                version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            Request::Authenticate { user, service } => self.authenticate(&user, &service, peer_uid),
        }
    }

    fn authenticate(&self, user: &str, service: &str, peer_uid: u32) -> Response {
        if let Err(e) = store::validate_user(user) {
            return Response::Denied { reason: e.to_string() };
        }
        // Root (sudo, login, display managers) may ask about anyone; everyone
        // else (screen lockers) only about themselves.
        if peer_uid != 0 && peer::username(peer_uid).as_deref() != Some(user) {
            warn!(peer_uid, user, service, "denied: caller may only authenticate itself");
            return Response::Denied { reason: "caller may only authenticate itself".into() };
        }
        if !self.config.core.enabled {
            return Response::Unavailable { reason: "face authentication is disabled".into() };
        }
        match store::load(&self.state_dir, user) {
            Ok(None) => Response::NotEnrolled,
            Ok(Some(_templates)) => {
                // Milestone M2: capture, detect, embed, check liveness, match.
                Response::Unavailable { reason: "recognition pipeline not implemented yet".into() }
            }
            Err(e) => {
                warn!(user, error = %e, "cannot load templates");
                Response::Unavailable { reason: "template store error".into() }
            }
        }
    }

    fn serve(&self, stream: UnixStream) -> anyhow::Result<()> {
        let uid = peer::uid(&stream).context("SO_PEERCRED")?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let request: Request = ipc::read_message(&mut BufReader::new(&stream))?;
        info!(uid, ?request, "request");
        let response = self.handle(request, uid);
        info!(uid, ?response, "response");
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
        .with_writer(std::io::stderr)
        .init();

    let args = Args::parse();
    let config = Config::load(&args.config)?;
    let daemon = Arc::new(Daemon { config, state_dir: args.state_dir });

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
        Daemon { config: Config::default(), state_dir: "/nonexistent/facegate".into() }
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
    fn disabled_is_unavailable() {
        let mut d = daemon();
        d.config.core.enabled = false;
        let r = d.handle(Request::Authenticate { user: "nobody".into(), service: "sudo".into() }, 0);
        assert!(matches!(r, Response::Unavailable { .. }));
    }
}
