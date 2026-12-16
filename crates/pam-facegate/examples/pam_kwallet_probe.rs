//! Test-only PAM module: in the session step, reads `kwallet5_key` the way
//! pam_kwallet5 does and prints whether that password opens the user's wallet.
//! Put it after `pam_facegate.so kwallet` in a test service and run `pamtest`
//! with PAMTEST_SESSION=1. Not installed.

use std::ffi::{CStr, c_char, c_int, c_void};

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_get_data(h: *mut c_void, name: *const c_char, data: *mut *const c_void) -> c_int;
    fn pam_get_item(h: *mut c_void, item: c_int, value: *mut *const c_void) -> c_int;
}

/// # Safety
/// Called by libpam with a valid handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_open_session(
    h: *mut c_void,
    _f: c_int,
    _c: c_int,
    _v: *const *const c_char,
) -> c_int {
    let mut user: *const c_void = std::ptr::null();
    // SAFETY: valid handle; PAM_USER = 2.
    unsafe { pam_get_item(h, 2, &mut user) };
    let user = if user.is_null() {
        String::new()
    } else {
        // SAFETY: PAM_USER is a NUL-terminated string when set.
        unsafe { CStr::from_ptr(user.cast()) }.to_string_lossy().into_owned()
    };
    let mut data: *const c_void = std::ptr::null();
    // SAFETY: valid handle; `data` is valid for writes.
    if unsafe { pam_get_data(h, c"kwallet5_key".as_ptr(), &mut data) } != 0 || data.is_null() {
        println!("probe: kwallet5_key: none");
        return 25; // PAM_IGNORE
    }
    // SAFETY: pam_kwallet5's contract: a NUL-terminated password.
    let password = unsafe { CStr::from_ptr(data.cast()) }.to_bytes();
    let home = std::path::PathBuf::from(format!("/home/{user}"));
    let opens = facegate_core::kwallet::read_salt(&home)
        .zip(std::fs::read(facegate_core::kwallet::wallet_path(&home)).ok())
        .map(|(salt, file)| {
            facegate_core::kwallet::opens(&file, &facegate_core::kwallet::derive(password, &salt))
        });
    println!("probe: kwallet5_key: {} chars; opens the wallet: {opens:?}", password.len());
    25
}

/// # Safety
/// Called by libpam.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_close_session(
    _h: *mut c_void,
    _f: c_int,
    _c: c_int,
    _v: *const *const c_char,
) -> c_int {
    25
}
