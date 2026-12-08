//! Run `pam_authenticate` for a service and user through the real libpam,
//! like a display manager does. Answers no prompts, so only non-interactive
//! modules (such as pam_facegate) can succeed.
//!
//! Usage (as root): `pamtest <service> <user>`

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
    fn pam_strerror(h: *mut c_void, err: c_int) -> *const c_char;
    fn pam_end(h: *mut c_void, status: c_int) -> c_int;
}

/// Refuse every prompt (PAM_CONV_ERR).
extern "C" fn no_conv(_n: c_int, _m: *mut *const c_void, _r: *mut *mut c_void, _a: *mut c_void) -> c_int {
    19
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, service, user] = args.as_slice() else {
        eprintln!("usage: pamtest <service> <user>");
        std::process::exit(2);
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
    // SAFETY: ends the handle exactly once.
    unsafe { pam_end(h, rc) };
    std::process::exit(if rc == 0 { 0 } else { 1 });
}
