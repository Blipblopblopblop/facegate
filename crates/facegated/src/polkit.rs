//! Ask polkit whether a process may perform a Facegate action.
//!
//! Used to let a user enrol their *own* face without sudo: polkit's
//! authentication agent asks for the user's own password first
//! (`auth_self`, see `packaging/polkit/`).

use std::collections::HashMap;

use zbus::zvariant::Value;

/// Action that allows enrolling a face for the calling user.
pub const ENROLL_ACTION: &str = "io.github.blipblopblopblop.facegate.enroll";
/// Reveal one's own wallet secret (set-up and recovery).
pub const WALLET_ACTION: &str = "io.github.blipblopblopblop.facegate.wallet";

/// Process start time (clock ticks since boot), as polkit's `unix-process` subject requires.
fn start_time(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Field 22; fields after the ")" that closes the command name start at field 3.
    stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()
}

/// `true` if polkit authorises `pid` (owned by `uid`) for `action`, prompting
/// the user through their session's authentication agent if needed.
pub fn check(pid: u32, uid: u32, action: &str) -> Result<bool, String> {
    let start = start_time(pid).ok_or("cannot read caller start time")?;
    let conn = zbus::blocking::Connection::system().map_err(|e| format!("system bus: {e}"))?;
    let mut subject: HashMap<&str, Value<'_>> = HashMap::new();
    subject.insert("pid", Value::U32(pid));
    subject.insert("start-time", Value::U64(start));
    subject.insert("uid", Value::I32(uid as i32));
    let details: HashMap<&str, &str> = HashMap::new();
    const ALLOW_USER_INTERACTION: u32 = 1;
    let reply = conn
        .call_method(
            Some("org.freedesktop.PolicyKit1"),
            "/org/freedesktop/PolicyKit1/Authority",
            Some("org.freedesktop.PolicyKit1.Authority"),
            "CheckAuthorization",
            &(("unix-process", subject), action, details, ALLOW_USER_INTERACTION, ""),
        )
        .map_err(|e| format!("polkit: {e}"))?;
    let (authorized, _challenge, _details): (bool, bool, HashMap<String, String>) =
        reply.body().deserialize().map_err(|e| format!("polkit reply: {e}"))?;
    Ok(authorized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_own_start_time() {
        assert!(start_time(std::process::id()).is_some_and(|t| t > 0));
        assert!(start_time(u32::MAX).is_none());
    }
}
