//! Protocol between clients (PAM module, CLI) and the `facegated` daemon.
//!
//! Transport: a Unix stream socket. Each message is one line of JSON.
//! The daemon authorises callers with `SO_PEERCRED`: an unprivileged caller may
//! only ask about its own account.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Default socket path (systemd `RuntimeDirectory=facegate`).
pub const DEFAULT_SOCKET: &str = "/run/facegate/facegated.sock";

/// Protocol version; bumped on incompatible changes.
pub const PROTOCOL_VERSION: u32 = 1;

/// Longest accepted message line, in bytes (large enough for a preview image).
pub const MAX_LINE: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// Liveness probe; also returns the protocol version.
    Ping,
    /// Try to authenticate `user` by face.
    Authenticate { user: String, service: String },
    /// Capture and store a new face for `user`. Allowed for root, or for the
    /// user themself after polkit authorisation (their own password).
    /// With `preview`, progress messages carry a small preview image.
    Enroll {
        user: String,
        label: String,
        #[serde(default)]
        preview: bool,
    },
    /// Delete one face (`id`) or all faces of `user` (root or the user).
    Remove { user: String, id: Option<u32> },
    /// List the enrolled faces of `user` (root or the user).
    List { user: String },
    /// The PAM module saw `user` authenticate with something other than their
    /// face (normally the password). Re-enables face authentication after a
    /// restart, the password interval, or a lockout (root or the user).
    PasswordConfirmed { user: String },
    /// The secret that is `user`'s KWallet password (created on first request).
    /// Root (the login screen's PAM session), or the user after polkit
    /// authorisation with their password (to set the wallet up, or recover it).
    WalletSecret { user: String },
    /// Subscribe to [`Event`]s (anyone; each watcher only sees what concerns it).
    /// The daemon answers with an endless stream of `event` messages.
    Watch,
}

/// A small grayscale preview image (base64 of `width * height` bytes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub data: String,
}

impl Preview {
    pub fn encode(width: u32, height: u32, pixels: &[u8]) -> Self {
        use base64::Engine as _;
        Self { width, height, data: base64::engine::general_purpose::STANDARD.encode(pixels) }
    }

    /// Decoded pixels, or `None` if the payload is malformed.
    pub fn pixels(&self) -> Option<Vec<u8>> {
        use base64::Engine as _;
        let v = base64::engine::general_purpose::STANDARD.decode(&self.data).ok()?;
        (v.len() == self.width as usize * self.height as usize).then_some(v)
    }
}

/// A secret string that never shows up in `Debug` output (logs).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// Summary of one enrolled face (no biometric data).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceInfo {
    pub id: u32,
    pub label: String,
    pub created: u64,
    pub samples: usize,
}

/// Outcome of a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Pong {
        protocol: u32,
        version: String,
    },
    /// Face matched and liveness passed.
    Success {
        similarity: f32,
    },
    /// A face was seen but did not match, or liveness failed.
    Failure {
        reason: String,
    },
    /// The user has no enrolled face; fall through to the next PAM module.
    NotEnrolled,
    /// Face auth cannot run (no camera, disabled, locked out, timeout ...); fall through.
    Unavailable {
        reason: String,
    },
    /// The caller may not make this request.
    Denied {
        reason: String,
    },
    /// A face was enrolled.
    Enrolled {
        id: u32,
        samples: usize,
    },
    /// The request was carried out (no data to return).
    Done,
    /// Answer to `wallet_secret`.
    Secret {
        secret: Secret,
    },
    /// Faces were removed.
    Removed {
        count: usize,
    },
    /// Enrolled faces of a user.
    Faces {
        faces: Vec<FaceInfo>,
    },
    /// The request failed for an operational reason (e.g. no face seen during enrolment).
    Error {
        reason: String,
    },
    /// Non-final enrolment progress; more messages follow.
    Progress {
        done: usize,
        needed: usize,
        hint: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview: Option<Preview>,
    },
    /// Something happened that a desktop overlay may show (answer to `watch`; more follow).
    Event {
        event: Event,
    },
}

impl Response {
    /// Whether this message ends the exchange.
    pub fn is_final(&self) -> bool {
        !matches!(self, Response::Progress { .. } | Response::Event { .. })
    }
}

/// How an authentication attempt ended, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Recognised.
    Success,
    /// A face was seen but did not match, or liveness failed.
    Failure,
    /// Could not decide (no face, dark image, no camera ...); the password is next.
    Unavailable,
}

/// A daemon activity report, streamed to `watch` subscribers. These drive the
/// on-screen overlay (Face ID style animation) in sessions and on the login screen.
///
/// Events never carry biometric templates. `enroll_progress` may carry a small
/// preview image; the daemon only sends that to the enrolled user and root.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// The camera is on and an attempt for `user` began.
    AuthStarted {
        user: String,
        service: String,
    },
    /// Whether a face is in view (sent when it changes).
    AuthFace {
        user: String,
        found: bool,
    },
    /// The attempt ended; `message` is short and human readable.
    AuthFinished {
        user: String,
        outcome: Outcome,
        message: String,
    },
    /// Enrolment began. `client_ui` is true when the requesting client draws its
    /// own progress (the settings app), so overlays need not.
    EnrollStarted {
        user: String,
        client_ui: bool,
    },
    EnrollProgress {
        user: String,
        done: usize,
        needed: usize,
        hint: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview: Option<Preview>,
    },
    EnrollFinished {
        user: String,
        ok: bool,
        message: String,
    },
    /// Sent when nothing else happened for a while, so both ends notice a dead connection.
    Keepalive,
}

impl Event {
    /// The account the event is about (`None` for keepalives).
    pub fn user(&self) -> Option<&str> {
        match self {
            Event::AuthStarted { user, .. }
            | Event::AuthFace { user, .. }
            | Event::AuthFinished { user, .. }
            | Event::EnrollStarted { user, .. }
            | Event::EnrollProgress { user, .. }
            | Event::EnrollFinished { user, .. } => Some(user),
            Event::Keepalive => None,
        }
    }

    /// Whether this is about enrolment rather than authentication.
    pub fn is_enroll(&self) -> bool {
        matches!(
            self,
            Event::EnrollStarted { .. } | Event::EnrollProgress { .. } | Event::EnrollFinished { .. }
        )
    }
}

/// Subscribe to daemon events and pass each one to `on_event` until it returns
/// `false` or the connection fails. Keepalives are filtered out.
pub fn watch(socket: &Path, mut on_event: impl FnMut(Event) -> bool) -> Result<()> {
    // Keepalives arrive at least every [`KEEPALIVE`]; allow some slack.
    let timeout = KEEPALIVE * 2 + Duration::from_secs(5);
    let r = call_stream(socket, &Request::Watch, timeout, |r| match r {
        Response::Event { event: Event::Keepalive } => true,
        Response::Event { event } => on_event(event.clone()),
        _ => true,
    })?;
    Err(Error::Ipc(format!("watch ended: {r:?}")))
}

/// Longest silence on a `watch` stream before the daemon sends a keepalive.
pub const KEEPALIVE: Duration = Duration::from_secs(20);

/// Send one request and wait for its response.
pub fn call(socket: &Path, request: &Request, timeout: Duration) -> Result<Response> {
    call_stream(socket, request, timeout, |_| true)
}

/// Send one request, pass every progress message to `on_progress`, and return
/// the final response. `timeout` applies to each message, not the whole exchange.
/// If `on_progress` returns `false` the connection is dropped (cancelling the
/// request on the daemon side) and an error is returned.
pub fn call_stream(
    socket: &Path,
    request: &Request,
    timeout: Duration,
    mut on_progress: impl FnMut(&Response) -> bool,
) -> Result<Response> {
    let ipc = |e: std::io::Error| Error::Ipc(format!("{}: {e}", socket.display()));

    let mut stream = UnixStream::connect(socket).map_err(ipc)?;
    stream.set_read_timeout(Some(timeout)).map_err(ipc)?;
    stream.set_write_timeout(Some(timeout)).map_err(ipc)?;

    let mut line = serde_json::to_string(request).map_err(|e| Error::Ipc(e.to_string()))?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(ipc)?;

    let mut reader = BufReader::new(stream);
    loop {
        let response: Response = read_message(&mut reader)?;
        if response.is_final() {
            return Ok(response);
        }
        if !on_progress(&response) {
            return Err(Error::Ipc("cancelled".into()));
        }
    }
}

/// Read one newline-terminated JSON message, refusing lines over [`MAX_LINE`].
pub fn read_message<T, R>(reader: &mut R) -> Result<T>
where
    T: for<'de> Deserialize<'de>,
    R: BufRead,
{
    let mut buf = Vec::new();
    let mut limited = Read::take(reader, MAX_LINE as u64 + 1);
    limited.read_until(b'\n', &mut buf).map_err(|e| Error::Ipc(e.to_string()))?;
    if buf.len() > MAX_LINE {
        return Err(Error::Ipc("message too long".into()));
    }
    if buf.is_empty() {
        return Err(Error::Ipc("connection closed".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| Error::Ipc(format!("bad message: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        let r = Request::Authenticate { user: "ali".into(), service: "sudo".into() };
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"type":"authenticate","user":"ali","service":"sudo"}"#
        );
        assert_eq!(serde_json::to_string(&Response::NotEnrolled).unwrap(), r#"{"type":"not_enrolled"}"#);
    }

    #[test]
    fn preview_roundtrip_and_finality() {
        let p = Preview::encode(2, 2, &[1, 2, 3, 4]);
        assert_eq!(p.pixels().unwrap(), vec![1, 2, 3, 4]);
        assert!(Preview { width: 3, ..p.clone() }.pixels().is_none());
        let r = Response::Progress { done: 1, needed: 8, hint: "x".into(), preview: Some(p) };
        assert!(!r.is_final());
        assert!(Response::NotEnrolled.is_final());
        let old = r#"{"type":"enroll","user":"a","label":"b"}"#;
        assert_eq!(
            serde_json::from_str::<Request>(old).unwrap(),
            Request::Enroll { user: "a".into(), label: "b".into(), preview: false }
        );
    }

    #[test]
    fn secrets_are_not_logged() {
        let r = Response::Secret { secret: Secret("hunter2".into()) };
        assert!(!format!("{r:?}").contains("hunter2"));
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"type":"secret","secret":"hunter2"}"#);
    }

    #[test]
    fn event_wire_format() {
        let e = Response::Event {
            event: Event::AuthFinished {
                user: "ali".into(),
                outcome: Outcome::Success,
                message: "ok".into(),
            },
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"type":"event","event":{"kind":"auth_finished","user":"ali","outcome":"success","message":"ok"}}"#
        );
        assert!(!e.is_final());
        assert_eq!(serde_json::to_string(&Request::Watch).unwrap(), r#"{"type":"watch"}"#);
        assert!(Event::EnrollStarted { user: "a".into(), client_ui: false }.is_enroll());
        assert_eq!(Event::Keepalive.user(), None);
    }

    #[test]
    fn reads_one_line() {
        let mut input = &b"{\"type\":\"ping\"}\n{\"type\":\"ping\"}\n"[..];
        let r: Request = read_message(&mut input).unwrap();
        assert_eq!(r, Request::Ping);
    }

    #[test]
    fn rejects_oversized_and_empty() {
        let big = vec![b'a'; MAX_LINE + 10];
        assert!(read_message::<Request, _>(&mut &big[..]).is_err());
        assert!(read_message::<Request, _>(&mut &b""[..]).is_err());
    }
}
