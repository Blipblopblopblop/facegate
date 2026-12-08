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
unsafe fn authenticate(pamh: *mut PamHandle) -> c_int {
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
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
    // A panic must never unwind into libpam's C frames.
    // SAFETY: libpam passes a valid handle.
    std::panic::catch_unwind(|| unsafe { authenticate(pamh) }).unwrap_or(code::PAM_AUTHINFO_UNAVAIL)
}

/// PAM entry point: credentials. Facegate sets none.
///
/// # Safety
/// Called by libpam.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_setcred(
    _pamh: *mut PamHandle,
    _flags: c_int,
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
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
