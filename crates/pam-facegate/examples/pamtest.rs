//! Run `pam_authenticate` for a service and user through the real libpam,
//! like a display manager does. Answers no prompts, so only non-interactive
//! modules (such as pam_facegate) can succeed.
//!
//! On success it calls `pam_setcred(PAM_ESTABLISH_CRED)` as applications do.
//! With a third argument it first switches PAM_USER to that account, as sudo
//! does with its target user.
//!
//! With PAMTEST_SESSION=1 it then opens and closes a session (see the
//! `pam_kwallet_probe` example module).
//!
//! Usage (as root): `pamtest <service> <user> [setcred-user]`

use std::ffi::{CStr, CString, c_char, c_int, c_void};

#[repr(C)]
struct PamConv {
    conv: extern "C" fn(c_int, *mut *const c_void, *mut *mut c_void, *mut c_void) -> c_int,
    appdata: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const PamConv,
        h: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_set_item(h: *mut c_void, item: c_int, value: *const c_void) -> c_int;
    fn pam_open_session(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_close_session(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_strerror(h: *mut c_void, err: c_int) -> *const c_char;
    fn pam_end(h: *mut c_void, status: c_int) -> c_int;
}

/// `struct pam_message`.
#[repr(C)]
struct PamMessage {
    style: c_int,
    msg: *const c_char,
}

/// Print informational and error messages; refuse every prompt (PAM_CONV_ERR).
extern "C" fn no_conv(n: c_int, m: *mut *const c_void, r: *mut *mut c_void, _a: *mut c_void) -> c_int {
    for i in 0..usize::try_from(n).unwrap_or(0) {
        // SAFETY: libpam passes `n` valid message pointers (Linux-PAM array-of-pointers layout).
        let msg = unsafe { &*(*m.add(i)).cast::<PamMessage>() };
        match msg.style {
            // PAM_ERROR_MSG, PAM_TEXT_INFO
            3 | 4 if !msg.msg.is_null() => {
                // SAFETY: non-null message text is a NUL-terminated string owned by the module.
                let text = unsafe { CStr::from_ptr(msg.msg) }.to_string_lossy();
                println!("[{}] {text}", if msg.style == 3 { "error" } else { "info" });
            }
            _ => return 19,
        }
    }
    // SAFETY: `r` is valid for writes; no responses are returned.
    unsafe { *r = std::ptr::null_mut() };
    0
}

/// Open and close a session (a probe module in the stack reports what it sees).
fn session(h: *mut c_void) {
    // SAFETY: live handle.
    let rc = unsafe { pam_open_session(h, 0) };
    println!("pam_open_session: {rc}");
    // SAFETY: live handle.
    unsafe { pam_close_session(h, 0) };
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (service, user, cred_user) = match args.as_slice() {
        [_, s, u] => (s, u, None),
        [_, s, u, c] => (s, u, Some(CString::new(c.as_str()).unwrap())),
        _ => {
            eprintln!("usage: pamtest <service> <user> [setcred-user]");
            std::process::exit(2);
        }
    };
    let (service, user) = (CString::new(service.as_str()).unwrap(), CString::new(user.as_str()).unwrap());
    let conv = PamConv { conv: no_conv, appdata: std::ptr::null_mut() };
    let mut h = std::ptr::null_mut();
    let started = std::time::Instant::now();
    // SAFETY: valid C strings and conversation; `h` receives the handle.
    let rc = unsafe { pam_start(service.as_ptr(), user.as_ptr(), &conv, &mut h) };
    assert_eq!(rc, 0, "pam_start failed: {rc}");
    // SAFETY: `h` is a live handle from pam_start.
    let rc = unsafe { pam_authenticate(h, 0) };
    // SAFETY: pam_strerror returns a static string for the handle.
    let msg = unsafe { CStr::from_ptr(pam_strerror(h, rc)) }.to_string_lossy();
    println!("pam_authenticate: {rc} ({msg}) after {:.2?}", started.elapsed());
    if rc == 0 {
        if let Some(c) = &cred_user {
            // SAFETY: live handle; PAM_USER (2) copies the string.
            unsafe { pam_set_item(h, 2, c.as_ptr().cast()) };
        }
        // SAFETY: live handle; PAM_ESTABLISH_CRED = 0x2.
        let cr = unsafe { pam_setcred(h, 0x2) };
        println!("pam_setcred: {cr}");
        if std::env::var_os("PAMTEST_SESSION").is_some() {
            session(h);
        }
    }
    // SAFETY: ends the handle exactly once.
    unsafe { pam_end(h, rc) };
    std::process::exit(if rc == 0 { 0 } else { 1 });
}
