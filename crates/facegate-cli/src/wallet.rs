//! `facegate wallet-setup` / `wallet-undo` / `wallet-secret`: switch the
//! user's KWallet between their login password and the Facegate wallet key.
//!
//! The wallet file is re-encrypted directly ([`facegate_core::kwallet`])
//! while KWallet's service (`ksecretd`) is stopped, then the service is
//! started again the way `pam_kwallet5` starts it at login (`--pam-login`,
//! key on a pipe), so the wallet is open again without any prompt.

use std::io::{BufRead as _, Write as _};
use std::os::fd::{AsFd, AsRawFd as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use facegate_core::ipc::{Request, Response};
use facegate_core::kwallet::{self, Key};

/// Ask the daemon for the wallet secret (polkit asks for the password).
pub fn secret() -> anyhow::Result<String> {
    let user = crate::target_user(None)?;
    // Long timeout: polkit waits for the password.
    match crate::request(&Request::WalletSecret { user }, Duration::from_secs(120))? {
        Response::Secret { secret } => Ok(secret.0),
        Response::Unavailable { reason } => anyhow::bail!("{reason}"),
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

struct Wallet {
    home: PathBuf,
    salt: Vec<u8>,
    file: Vec<u8>,
}

impl Wallet {
    fn find() -> anyhow::Result<Self> {
        let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
        let salt = kwallet::read_salt(&home).with_context(|| {
            format!(
                "no PAM-unlocked KWallet found ({}); log in once with your password first",
                kwallet::salt_path(&home).display()
            )
        })?;
        let path = kwallet::wallet_path(&home);
        let file = std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        // Rejects GPG and old wallets before anything changes.
        kwallet::opens(&file, &[0; kwallet::KEY_LEN])?;
        Ok(Self { home, salt, file })
    }

    fn key(&self, password: &str) -> Key {
        kwallet::derive(password.as_bytes(), &self.salt)
    }

    fn opens(&self, key: &Key) -> bool {
        kwallet::opens(&self.file, key).unwrap_or(false)
    }
}

/// Read a password from the terminal without echo (or a line from stdin when
/// it is not a terminal).
fn read_password(prompt: &str) -> anyhow::Result<String> {
    use rustix::termios::{self, LocalModes, OptionalActions};
    print!("{prompt}");
    std::io::stdout().flush()?;
    let stdin = std::io::stdin();
    let saved = termios::tcgetattr(stdin.as_fd()).ok();
    if let Some(saved) = &saved {
        let mut quiet = saved.clone();
        quiet.local_modes.remove(LocalModes::ECHO);
        termios::tcsetattr(stdin.as_fd(), OptionalActions::Now, &quiet)?;
    }
    let mut line = String::new();
    let read = stdin.lock().read_line(&mut line);
    if let Some(saved) = &saved {
        termios::tcsetattr(stdin.as_fd(), OptionalActions::Now, saved)?;
        println!();
    }
    read?;
    Ok(line.trim_end_matches(['\n', '\r']).to_owned())
}

fn quiet(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).stderr(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The wallet's lock state from ksecretd (Secret Service); `None` when not running.
fn wallet_locked() -> Option<bool> {
    let path = format!("/org/freedesktop/secrets/collection/{}", kwallet::WALLET);
    let props = "org.freedesktop.DBus.Properties.Get";
    let out = quiet(
        "qdbus6",
        &["org.freedesktop.secrets", &path, props, "org.freedesktop.Secret.Collection", "Locked"],
    )?;
    Some(out != "false")
}

fn wallet_is_open() -> bool {
    wallet_locked() == Some(false)
}

/// PIDs of the KWallet service on this session bus (`ksecretd`; it owns both names).
fn ksecretd_pids() -> Vec<String> {
    let mut pids: Vec<String> = ["org.kde.ksecretd", "org.freedesktop.secrets"]
        .iter()
        .filter_map(|name| {
            quiet(
                "qdbus6",
                &["org.freedesktop.DBus", "/", "org.freedesktop.DBus.GetConnectionUnixProcessID", name],
            )
        })
        .filter(|pid| pid.parse::<u32>().is_ok())
        .collect();
    pids.sort();
    pids.dedup();
    pids
}

fn alive(pid: &str) -> bool {
    Path::new("/proc").join(pid).exists()
}

/// Close the wallet (KWallet saves it) and stop its service, so nothing writes
/// the file while it is re-encrypted.
fn stop_kwallet() -> anyhow::Result<()> {
    let pids = ksecretd_pids();
    if pids.is_empty() {
        return Ok(());
    }
    // Closing saves the wallet. Wait for it, so no recent change is lost.
    let collection = format!("/org/freedesktop/secrets/collection/{}", kwallet::WALLET);
    quiet(
        "busctl",
        &["--user", "call", "org.freedesktop.secrets", "/org/freedesktop/secrets"]
            .into_iter()
            .chain(["org.freedesktop.Secret.Service", "Lock", "ao", "1", &collection])
            .collect::<Vec<_>>(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while wallet_locked() == Some(false) {
        anyhow::ensure!(Instant::now() < deadline, "KWallet did not close the wallet; nothing changed");
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut args = vec!["-TERM"];
    args.extend(pids.iter().map(String::as_str));
    quiet("kill", &args);
    let deadline = Instant::now() + Duration::from_secs(5);
    while pids.iter().any(|p| alive(p)) {
        anyhow::ensure!(Instant::now() < deadline, "KWallet's service (ksecretd) did not stop");
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Start `ksecretd` as pam_kwallet5 does, handing it `key`: it opens the wallet
/// with it. Runs in its own scope so it outlives this terminal.
fn start_kwallet(key: &Key) -> anyhow::Result<()> {
    use rustix::io::{FdFlags, fcntl_setfd};
    let (reader, mut writer) = std::io::pipe()?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    let sock_path = Path::new(&runtime).join(format!("facegate-ksecretd-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock_path);
    let listener = std::os::unix::net::UnixListener::bind(&sock_path)?;
    // The child inherits exactly these two descriptors.
    fcntl_setfd(&reader, FdFlags::empty())?;
    fcntl_setfd(&listener, FdFlags::empty())?;
    let child = Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "--slice=background.slice", "--"])
        .arg("/usr/bin/ksecretd")
        .args(["--pam-login", &reader.as_raw_fd().to_string(), &listener.as_raw_fd().to_string()])
        .env("PAM_KWALLET5_LOGIN", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("cannot start ksecretd");
    drop(reader);
    drop(listener);
    let result = child.and_then(|_child| {
        writer.write_all(key)?;
        drop(writer);
        // Then the environment (`pam_kwallet_init` sends it at login). It
        // already has ours, so send nothing; it only waits for the hang-up.
        drop(connect_retry(&sock_path)?);
        Ok(())
    });
    let _ = std::fs::remove_file(&sock_path);
    result?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !wallet_is_open() {
        anyhow::ensure!(Instant::now() < deadline, "KWallet started but did not open the wallet");
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn connect_retry(path: &Path) -> anyhow::Result<std::os::unix::net::UnixStream> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match std::os::unix::net::UnixStream::connect(path) {
            Ok(s) => return Ok(s),
            Err(e) if Instant::now() > deadline => return Err(e).context("ksecretd did not take the key"),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Re-encrypt the wallet from `old` to `new` and reopen it with `new`.
fn switch(wallet: &Wallet, old: &Key, new: &Key) -> anyhow::Result<()> {
    stop_kwallet()?;
    // Read again: KWallet saved it while closing.
    let path = kwallet::wallet_path(&wallet.home);
    let file = std::fs::read(&path)?;
    let moved = kwallet::rekey(&file, old, new)?;
    let stamp =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let backup = path.with_extension(format!("kwl.facegate-backup-{stamp}"));
    write_private(&backup, &file)?;
    let tmp = path.with_extension("kwl.facegate-new");
    write_private(&tmp, &moved)?;
    std::fs::rename(&tmp, &path)?;
    println!("Wallet re-encrypted (previous file kept as {}).", backup.display());
    if let Err(e) = start_kwallet(new) {
        println!("Note: {e:#}. KWallet opens with the new key at your next login.");
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

fn pam(command: &str) -> anyhow::Result<()> {
    let ok =
        Command::new("pkexec").args(["/usr/bin/facegate-pam", command]).status().is_ok_and(|s| s.success());
    anyhow::ensure!(ok, "could not update the login PAM stack (facegate-pam {command})");
    Ok(())
}

pub fn setup() -> anyhow::Result<()> {
    let wallet = Wallet::find()?;
    println!(
        "Your wallet's password becomes a random key that Facegate keeps sealed to this\n\
         computer's TPM. At every login (face or password) Facegate hands it to KWallet,\n\
         so the wallet opens by itself.\n"
    );
    let secret = secret()?;
    let new = wallet.key(&secret);
    if wallet.opens(&new) {
        println!("The wallet already uses the Facegate key.");
        if !wallet_is_open() {
            stop_kwallet()?;
            match start_kwallet(&new) {
                Ok(()) => println!("Wallet opened."),
                Err(e) => println!("Note: {e:#}. KWallet opens with the key at your next login."),
            }
        }
    } else {
        anyhow::ensure!(
            kwallet::usable(&new),
            "KWallet cannot use this key (1 in 30 000 chance). Run `sudo rm /var/lib/facegate/wallets/$USER.sealed` and try again."
        );
        let mut old = None;
        for _ in 0..3 {
            let password = read_password("Current wallet password (normally your login password): ")?;
            let key = wallet.key(&password);
            if wallet.opens(&key) {
                old = Some(key);
                break;
            }
            println!("That does not open the wallet.");
        }
        let old = old.context("wallet password not confirmed; nothing changed")?;
        switch(&wallet, &old, &new)?;
    }
    pam("wallet-enable")?;
    println!(
        "Done. From the next login on, KWallet opens by itself.\n\
         Recovery: `facegate wallet-secret` shows the key (it is the wallet password now);\n\
         keep a copy in case the TPM is cleared. `facegate wallet-undo` goes back."
    );
    Ok(())
}

pub fn undo() -> anyhow::Result<()> {
    let wallet = Wallet::find()?;
    let secret = secret()?;
    let current = wallet.key(&secret);
    if wallet.opens(&current) {
        println!("The wallet's password goes back to your login password.");
        let password = loop {
            let a = read_password("Login password: ")?;
            let b = read_password("Again: ")?;
            if a == b && !a.is_empty() {
                break a;
            }
            println!("They do not match.");
        };
        let old = wallet.key(&password);
        anyhow::ensure!(
            kwallet::usable(&old),
            "KWallet cannot use this password; choose another one in KWallet Manager"
        );
        switch(&wallet, &current, &old)?;
    } else {
        println!("The wallet does not use the Facegate key; only the login hook is removed.");
    }
    pam("wallet-disable")?;
    println!("Done. KWallet opens with your login password again (password logins only).");
    Ok(())
}
