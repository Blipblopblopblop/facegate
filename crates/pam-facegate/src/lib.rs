//! `pam_facegate.so`: a deliberately small PAM module.
//!
//! It never opens the camera or runs a model itself. It reads the user name,
//! refuses remote sessions, asks `facegated` over a Unix socket and maps the
//! answer to a PAM return code. Any error, panic or timeout becomes
//! `PAM_AUTHINFO_UNAVAIL`, so the PAM stack falls through to the password.
//!
//! Recommended stack entry (see `docs/user/INSTALL.md`):
//!
//! ```text
//! auth  sufficient  pam_facegate.so
//! ```
//!
//! Module options:
//!
//! * `noninteractive`: the stack is retried by its application without user
//!   action (KDE lock screen `kde-face`); every attempt takes at least
//!   [`NONINTERACTIVE_MIN`] so a quick "unavailable" does not turn into a busy loop.
//! * `report_only`: never authenticate; only report successful logins (see below).
//!
//! After a successful authentication the application calls `pam_setcred`. If
//! the face did not do it (the password did), the module tells the daemon, which
//! re-arms face authentication after a restart, the password interval, or a
//! lockout, like Touch ID. `report_only` lines put that report into stacks that
//! do not use the face themselves (e.g. the login screen).

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::Path;
use std::time::Duration;

use facegate_core::config::Config;
use facegate_core::ipc::{self, Request, Response};

/// PAM return codes (Linux-PAM `_pam_types.h`).
pub mod code {
    use std::ffi::c_int;
    pub const PAM_SUCCESS: c_int = 0;
    pub const PAM_AUTH_ERR: c_int = 7;
    pub const PAM_AUTHINFO_UNAVAIL: c_int = 9;
    pub const PAM_USER_UNKNOWN: c_int = 10;
    pub const PAM_IGNORE: c_int = 25;
}

const PAM_SERVICE: c_int = 1;
const PAM_USER: c_int = 2;
/// `pam_setcred` flags that mean "credentials are being granted".
const PAM_ESTABLISH_CRED: c_int = 0x2;
const PAM_REINITIALIZE_CRED: c_int = 0x8;
const PAM_REFRESH_CRED: c_int = 0x10;

/// Shortest attempt in `noninteractive` mode.
pub const NONINTERACTIVE_MIN: Duration = Duration::from_millis(2500);

/// Name of the per-handle marker recording whether the face authenticated.
const DATA_NAME: &CStr = c"pam_facegate_face";
/// Marker values (only their addresses matter).
static FACE_OK: u8 = 1;
static FACE_NOT: u8 = 0;
const PAM_RHOST: c_int = 4;
const PAM_CONV: c_int = 5;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;

/// `struct pam_message`.
#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

/// `struct pam_response`.
#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

/// `struct pam_conv`.
#[repr(C)]
struct PamConv {
    conv: Option<
        unsafe extern "C" fn(c_int, *mut *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int,
    >,
    appdata_ptr: *mut c_void,
}

/// Opaque `pam_handle_t`.
#[repr(C)]
#[derive(Debug)]
pub struct PamHandle {
    _private: [u8; 0],
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_get_user(pamh: *mut PamHandle, user: *mut *const c_char, prompt: *const c_char) -> c_int;
    fn pam_get_item(pamh: *const PamHandle, item_type: c_int, item: *mut *const c_void) -> c_int;
    fn pam_set_data(
        pamh: *mut PamHandle,
        name: *const c_char,
        data: *mut c_void,
        cleanup: Option<unsafe extern "C" fn(*mut PamHandle, *mut c_void, c_int)>,
    ) -> c_int;
    fn pam_get_data(pamh: *const PamHandle, name: *const c_char, data: *mut *const c_void) -> c_int;
}

/// Options given on the module's line in the PAM stack.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub noninteractive: bool,
    pub report_only: bool,
}

impl Options {
    pub fn parse<'a>(args: impl IntoIterator<Item = &'a str>) -> Self {
        let mut o = Self::default();
        for a in args {
            match a {
                "noninteractive" => o.noninteractive = true,
                "report_only" => o.report_only = true,
                _ => {}
            }
        }
        o
    }

    /// # Safety
    /// `argv` must hold `argc` valid C strings, as libpam passes them.
    unsafe fn from_argv(argc: c_int, argv: *const *const c_char) -> Self {
        if argv.is_null() {
            return Self::default();
        }
        let n = usize::try_from(argc).unwrap_or(0);
        // SAFETY: libpam passes `argc` valid NUL-terminated strings.
        let args: Vec<String> =
            (0..n).map(|i| unsafe { CStr::from_ptr(*argv.add(i)) }.to_string_lossy().into_owned()).collect();
        Self::parse(args.iter().map(String::as_str))
    }
}

/// Record in the handle whether the face authenticated.
///
/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn mark(pamh: *mut PamHandle, face_ok: bool) {
    let marker: *const u8 = if face_ok { &FACE_OK } else { &FACE_NOT };
    // SAFETY: valid handle; the data is a pointer to a static, so no cleanup is needed.
    unsafe { pam_set_data(pamh, DATA_NAME.as_ptr(), marker.cast_mut().cast(), None) };
}

/// Whether this handle's authentication was done by the face.
///
/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn face_did_it(pamh: *mut PamHandle) -> bool {
    let mut data: *const c_void = std::ptr::null();
    // SAFETY: valid handle; `data` is valid for writes.
    let rc = unsafe { pam_get_data(pamh, DATA_NAME.as_ptr(), &mut data) };
    // PAM_NO_MODULE_DATA (never marked, e.g. a `report_only` line) counts as "not the face".
    rc == code::PAM_SUCCESS && std::ptr::eq(data.cast::<u8>(), &FACE_OK)
}

/// Map a daemon response to a PAM return code.
pub fn map_response(response: &Response) -> c_int {
    match response {
        Response::Success { .. } => code::PAM_SUCCESS,
        Response::Failure { .. } => code::PAM_AUTH_ERR,
        _ => code::PAM_AUTHINFO_UNAVAIL,
    }
}

/// Show an informational (or error) message through the application's conversation function.
///
/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn say(pamh: *mut PamHandle, text: &str, error: bool) {
    let Ok(text) = std::ffi::CString::new(text) else { return };
    let mut conv: *const c_void = std::ptr::null();
    // SAFETY: valid handle per contract; `conv` is valid for writes.
    if unsafe { pam_get_item(pamh, PAM_CONV, &mut conv) } != code::PAM_SUCCESS || conv.is_null() {
        return;
    }
    // SAFETY: the PAM_CONV item is a `struct pam_conv` owned by the application.
    let conv = unsafe { &*conv.cast::<PamConv>() };
    let Some(f) = conv.conv else { return };
    let msg = PamMessage { msg_style: if error { PAM_ERROR_MSG } else { PAM_TEXT_INFO }, msg: text.as_ptr() };
    let mut msg_ptr: *const PamMessage = &msg;
    let mut resp: *mut PamResponse = std::ptr::null_mut();
    // SAFETY: one valid message; the application allocates `resp` with malloc.
    unsafe { f(1, &mut msg_ptr, &mut resp, conv.appdata_ptr) };
    if !resp.is_null() {
        // SAFETY: per the PAM conversation contract the module frees the response array and strings.
        unsafe {
            if !(*resp).resp.is_null() {
                libc::free((*resp).resp.cast());
            }
            libc::free(resp.cast());
        }
    }
}

/// The message to show for a daemon response, if any.
pub fn message_for(response: &Response) -> Option<(String, bool)> {
    match response {
        Response::Success { .. } => Some(("Face recognised.".into(), false)),
        Response::Failure { reason } => Some((format!("Face not recognised: {reason}"), true)),
        Response::Unavailable { reason } => Some((format!("Face unlock unavailable: {reason}"), false)),
        _ => None,
    }
}

/// Read a string PAM item. Returns `None` when unset or empty.
///
/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn get_string_item(pamh: *mut PamHandle, item: c_int) -> Option<String> {
    let mut ptr: *const c_void = std::ptr::null();
    // SAFETY: `pamh` is valid per the caller's contract; `ptr` is valid for writes.
    let rc = unsafe { pam_get_item(pamh, item, &mut ptr) };
    if rc != code::PAM_SUCCESS || ptr.is_null() {
        return None;
    }
    // SAFETY: string items are NUL-terminated C strings owned by PAM.
    let s = unsafe { CStr::from_ptr(ptr.cast::<c_char>()) };
    Some(s.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}

/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn authenticate(pamh: *mut PamHandle, options: Options) -> c_int {
    if options.report_only {
        return code::PAM_IGNORE;
    }
    // SAFETY: forwarded caller contract.
    unsafe { mark(pamh, false) };
    let started = std::time::Instant::now();
    // SAFETY: forwarded caller contract.
    let rc = unsafe { try_face(pamh) };
    if rc == code::PAM_SUCCESS {
        // SAFETY: forwarded caller contract.
        unsafe { mark(pamh, true) };
    }
    if options.noninteractive
        && let Some(rest) = NONINTERACTIVE_MIN.checked_sub(started.elapsed())
    {
        std::thread::sleep(rest);
    }
    rc
}

/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn try_face(pamh: *mut PamHandle) -> c_int {
    let config = Config::load(Path::new(facegate_core::DEFAULT_CONFIG_PATH)).unwrap_or_default();
    if !config.core.enabled {
        return code::PAM_IGNORE;
    }

    // SAFETY: forwarded caller contract.
    if config.core.deny_remote && unsafe { get_string_item(pamh, PAM_RHOST) }.is_some() {
        return code::PAM_AUTHINFO_UNAVAIL;
    }

    let mut user_ptr: *const c_char = std::ptr::null();
    // SAFETY: `pamh` is valid; a null prompt selects PAM's default prompt.
    let rc = unsafe { pam_get_user(pamh, &mut user_ptr, std::ptr::null()) };
    if rc != code::PAM_SUCCESS || user_ptr.is_null() {
        return code::PAM_USER_UNKNOWN;
    }
    // SAFETY: on success PAM returns a NUL-terminated string it owns.
    let Ok(user) = unsafe { CStr::from_ptr(user_ptr) }.to_str().map(str::to_owned) else {
        return code::PAM_USER_UNKNOWN;
    };
    // SAFETY: forwarded caller contract.
    let service = unsafe { get_string_item(pamh, PAM_SERVICE) }.unwrap_or_default();

    let socket = Path::new(ipc::DEFAULT_SOCKET);
    // Stay silent for users without a face: ask first (fast, no camera).
    match ipc::call(socket, &Request::List { user: user.clone() }, Duration::from_secs(2)) {
        Ok(Response::Faces { faces }) if !faces.is_empty() => {}
        _ => return code::PAM_AUTHINFO_UNAVAIL,
    }
    let messages = config.core.show_messages;
    if messages {
        // SAFETY: forwarded caller contract.
        unsafe { say(pamh, "Looking for your face…", false) };
    }
    // Give the daemon the configured attempt time plus a margin for IPC.
    let timeout = Duration::from_secs(u64::from(config.core.timeout_secs) + 2);
    match ipc::call(socket, &Request::Authenticate { user, service }, timeout) {
        Ok(response) => {
            if messages && let Some((text, error)) = message_for(&response) {
                // SAFETY: forwarded caller contract.
                unsafe { say(pamh, &text, error) };
            }
            map_response(&response)
        }
        Err(_) => code::PAM_AUTHINFO_UNAVAIL,
    }
}

/// PAM entry point: authenticate.
///
/// # Safety
/// Called by libpam with a valid handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_authenticate(
    pamh: *mut PamHandle,
    _flags: c_int,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    // A panic must never unwind into libpam's C frames.
    // SAFETY: libpam passes a valid handle and arguments.
    std::panic::catch_unwind(|| unsafe { authenticate(pamh, Options::from_argv(argc, argv)) })
        .unwrap_or(code::PAM_AUTHINFO_UNAVAIL)
}

/// Whether `pam_setcred` flags mean a successful authentication is being completed.
pub fn grants_credentials(flags: c_int) -> bool {
    flags & (PAM_ESTABLISH_CRED | PAM_REINITIALIZE_CRED | PAM_REFRESH_CRED) != 0
}

/// # Safety
/// `pamh` must be the handle PAM passed to this module.
unsafe fn setcred(pamh: *mut PamHandle, flags: c_int) {
    // SAFETY: forwarded caller contract.
    if !grants_credentials(flags) || unsafe { face_did_it(pamh) } {
        return;
    }
    // SAFETY: forwarded caller contract.
    let Some(user) = (unsafe { get_string_item(pamh, PAM_USER) }) else { return };
    let req = Request::PasswordConfirmed { user };
    // Best effort: a missing daemon must never slow down or break a login.
    let _ = ipc::call(Path::new(ipc::DEFAULT_SOCKET), &req, Duration::from_millis(800));
}

/// PAM entry point: credentials. Facegate sets none, but uses the call to
/// learn that the user just authenticated without their face.
///
/// # Safety
/// Called by libpam.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_setcred(
    pamh: *mut PamHandle,
    flags: c_int,
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
    // SAFETY: libpam passes a valid handle.
    let _ = std::panic::catch_unwind(|| unsafe { setcred(pamh, flags) });
    code::PAM_IGNORE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages() {
        assert_eq!(message_for(&Response::Success { similarity: 0.9 }).unwrap().0, "Face recognised.");
        assert!(message_for(&Response::Failure { reason: "x".into() }).unwrap().1);
        assert!(message_for(&Response::NotEnrolled).is_none());
    }

    #[test]
    fn options_and_flags() {
        assert_eq!(Options::parse(["noninteractive"]), Options { noninteractive: true, report_only: false });
        assert_eq!(
            Options::parse(["report_only", "bogus"]),
            Options { noninteractive: false, report_only: true }
        );
        assert!(grants_credentials(PAM_ESTABLISH_CRED));
        assert!(grants_credentials(PAM_REFRESH_CRED | 0x8000));
        assert!(!grants_credentials(0x4), "PAM_DELETE_CRED");
    }

    #[test]
    fn only_success_grants_access() {
        assert_eq!(map_response(&Response::Success { similarity: 0.9 }), code::PAM_SUCCESS);
        assert_eq!(map_response(&Response::Failure { reason: String::new() }), code::PAM_AUTH_ERR);
        for r in [
            Response::NotEnrolled,
            Response::Unavailable { reason: String::new() },
            Response::Denied { reason: String::new() },
            Response::Pong { protocol: 1, version: String::new() },
        ] {
            assert_eq!(map_response(&r), code::PAM_AUTHINFO_UNAVAIL, "{r:?}");
        }
    }
}
