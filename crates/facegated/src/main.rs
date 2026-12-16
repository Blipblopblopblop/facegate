//! `facegated`: the Facegate system daemon.
//!
//! Runs as a hardened systemd service, owns the camera and the template
//! store, and answers requests from the PAM module and CLI over a Unix socket.
//! Keeping the heavy work here keeps the PAM module (which runs inside
//! `sudo`, `login`, display managers and screen lockers) tiny.

mod bus;
mod engine;
mod peer;
mod polkit;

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
use facegate_core::ipc::{self, Event, Request, Response};
use facegate_core::store;
use peer::Peer;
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
    /// Root, or the user themself after polkit authorisation of the action
    /// (own password; never the face).
    RootOrAuthorisedSelf(&'static str),
    /// Root or the user themself.
    RootOrSelf,
}

impl Daemon {
    fn check(&self, user: &str, peer: Peer, access: Access) -> Result<(), Response> {
        store::validate_user(user).map_err(|e| Response::Denied { reason: e.to_string() })?;
        if peer.uid == 0 {
            return Ok(());
        }
        // Root (sudo, login, display managers) may ask about anyone; everyone
        // else (screen lockers, the CLI, the settings app) only about themselves.
        if peer::username(peer.uid).as_deref() != Some(user) {
            warn!(peer.uid, user, ?access, "request denied: other account");
            return Err(Response::Denied { reason: "caller may only act on its own account".into() });
        }
        match access {
            Access::RootOrSelf => Ok(()),
            Access::RootOrAuthorisedSelf(action) => {
                // The polkit prompt this triggers must be answered with the password.
                let password_only = self.engine.password_only(user);
                let verdict = polkit::check(peer.pid, peer.uid, action);
                drop(password_only);
                match verdict {
                    Ok(true) => Ok(()),
                    Ok(false) => {
                        Err(Response::Denied { reason: "not authorised (password not confirmed)".into() })
                    }
                    Err(e) => {
                        warn!(error = %e, "polkit check failed");
                        Err(Response::Denied {
                            reason: format!("cannot confirm authorisation ({e}); use sudo"),
                        })
                    }
                }
            }
        }
    }

    #[cfg(test)]
    fn handle(&self, request: Request, peer: Peer) -> Response {
        self.handle_stream(request, peer, &mut |_| true)
    }

    fn handle_stream(
        &self,
        request: Request,
        peer: Peer,
        progress: &mut dyn FnMut(Response) -> bool,
    ) -> Response {
        let (user, access) = match &request {
            Request::Ping => {
                return Response::Pong {
                    protocol: ipc::PROTOCOL_VERSION,
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                };
            }
            Request::Watch => {
                return Response::Error { reason: "watch is a streaming request".into() };
            }
            Request::Enroll { user, .. } => (user, Access::RootOrAuthorisedSelf(polkit::ENROLL_ACTION)),
            Request::WalletSecret { user } => (user, Access::RootOrAuthorisedSelf(polkit::WALLET_ACTION)),
            Request::Authenticate { user, .. }
            | Request::Remove { user, .. }
            | Request::List { user }
            | Request::PasswordConfirmed { user } => (user, Access::RootOrSelf),
        };
        if let Err(r) = self.check(user, peer, access) {
            return r;
        }
        match &request {
            Request::Ping | Request::Watch => unreachable!("handled above"),
            Request::Authenticate { user, service } => self.engine.authenticate(user, service),
            Request::Enroll { user, label, preview } => self.engine.enroll(user, label, *preview, progress),
            Request::Remove { user, id } => self.engine.remove(user, *id),
            Request::List { user } => self.engine.list(user),
            Request::PasswordConfirmed { user } => self.engine.password_confirmed(user),
            Request::WalletSecret { user } => self.engine.wallet_secret(user),
        }
    }

    fn serve(&self, stream: UnixStream) -> anyhow::Result<()> {
        let peer = peer::credentials(&stream).context("SO_PEERCRED")?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let request: Request = ipc::read_message(&mut BufReader::new(&stream))?;
        debug!(?peer, ?request, "request");
        let send = |r: &Response| -> bool {
            serde_json::to_string(r)
                .map(|mut l| {
                    l.push('\n');
                    l
                })
                .is_ok_and(|l| (&stream).write_all(l.as_bytes()).is_ok())
        };
        if request == Request::Watch {
            return self.watch(peer, &send);
        }
        let response = self.handle_stream(request, peer, &mut |r| send(&r));
        debug!(?peer, ?response, "response");
        anyhow::ensure!(send(&response), "client went away");
        Ok(())
    }
}

impl Daemon {
    /// Stream events to a subscriber until it goes away.
    fn watch(&self, peer: Peer, send: &dyn Fn(&Response) -> bool) -> anyhow::Result<()> {
        let name = peer::username(peer.uid);
        let greeter = name.as_ref().is_some_and(|n| self.engine.config.ui.greeter_users.contains(n));
        let Some(sub) = self.engine.bus.subscribe(bus::Viewer { uid: peer.uid, name, greeter }) else {
            send(&Response::Denied { reason: "too many watchers for this account".into() });
            anyhow::bail!("watch refused: too many subscriptions for uid {}", peer.uid);
        };
        debug!(?peer, greeter, "watcher subscribed");
        loop {
            let event = match sub.rx.recv_timeout(ipc::KEEPALIVE) {
                Ok(e) => e,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Event::Keepalive,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            };
            if !send(&Response::Event { event }) {
                debug!(?peer, "watcher left");
                return Ok(());
            }
        }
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
    let mut engine = Engine::new(config, args.state_dir);
    match store::SealKey::from_credentials() {
        Some(Ok(key)) => {
            match store::migrate(&engine.state_dir, &key) {
                Ok(0) => {}
                Ok(n) => info!(count = n, "encrypted existing template files"),
                Err(e) => warn!(error = %e, "cannot encrypt existing template files"),
            }
            info!("template files are encrypted");
            engine.key = Some(key);
        }
        Some(Err(e)) => warn!(error = %e, "template key unusable; templates stay unencrypted"),
        None => warn!(
            "no template key ({}); templates are not encrypted at rest. Create it with `facegate-keygen`",
            store::KEY_CREDENTIAL
        ),
    }
    if let Some(run) = args.socket.parent() {
        engine.keep_passwords_in(run.join("passwords.json"));
    }
    let daemon = Arc::new(Daemon { engine });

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

    fn user(uid: u32) -> Peer {
        Peer { pid: std::process::id(), uid }
    }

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
        assert!(matches!(daemon().handle(Request::Ping, user(1000)), Response::Pong { protocol: 1, .. }));
    }

    #[test]
    fn root_gets_not_enrolled_for_unknown_user() {
        let r =
            daemon().handle(Request::Authenticate { user: "nobody".into(), service: "sudo".into() }, user(0));
        assert_eq!(r, Response::NotEnrolled);
    }

    #[test]
    fn bad_user_name_is_denied() {
        let r =
            daemon().handle(Request::Authenticate { user: "../x".into(), service: "sudo".into() }, user(0));
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn enroll_for_another_account_is_denied() {
        let r = daemon()
            .handle(Request::Enroll { user: "root".into(), label: "x".into(), preview: false }, user(65534));
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn wallet_secret_of_another_account_is_denied() {
        let r = daemon().handle(Request::WalletSecret { user: "root".into() }, user(65534));
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn wallet_secret_needs_the_template_key() {
        // Root may ask, but without a sealing key the secret is never created.
        let r = daemon().handle(Request::WalletSecret { user: "nobody".into() }, user(0));
        assert!(matches!(r, Response::Unavailable { reason } if reason.contains("facegate-keygen")));
    }

    #[test]
    fn other_users_are_denied() {
        let r = daemon().handle(Request::List { user: "root".into() }, user(65534));
        assert!(matches!(r, Response::Denied { .. }));
    }

    #[test]
    fn disabled_is_unavailable() {
        let mut d = daemon();
        d.engine.config.core.enabled = false;
        let r = d.handle(Request::Authenticate { user: "nobody".into(), service: "sudo".into() }, user(0));
        assert!(matches!(r, Response::Unavailable { .. }));
    }
}
