//! `facegate`: administration and diagnostics CLI.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand};
use facegate_camera::SensorKind;
use facegate_core::config::Config;
use facegate_core::ipc::{self, Request, Response};
use facegate_emitter::EmitterConfig;

#[derive(Debug, Parser)]
#[command(name = "facegate", version, about = "Face authentication for Linux")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List video devices and whether they look like IR cameras.
    Devices {
        /// Print JSON instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// Check that the daemon is running and reachable.
    Status,
    /// Validate a configuration file.
    CheckConfig {
        #[arg(default_value = facegate_core::DEFAULT_CONFIG_PATH)]
        path: PathBuf,
    },
    /// Switch on an IR emitter using a saved emitter configuration.
    EmitterApply {
        /// TOML file with device, unit, selector and control.
        file: PathBuf,
    },
    /// Find the control that switches the IR emitter on and save it (run with sudo, in front of the camera).
    EmitterConfigure {
        /// Video node; default: the first IR camera.
        #[arg(long)]
        device: Option<PathBuf>,
        /// Directory to save the configuration in.
        #[arg(long, default_value = "/etc/facegate/emitters")]
        out: PathBuf,
    },
    /// Show the IR emitter (UVC extension unit) controls of a camera.
    EmitterProbe {
        /// Video node, e.g. /dev/video2.
        device: PathBuf,
    },
    /// Check cameras, configuration, daemon and PAM module installation.
    Doctor,
    /// Enrol a new face. Asks for your password (polkit) unless run with sudo.
    Enroll {
        #[arg(long)]
        user: Option<String>,
        #[arg(long, default_value = "default")]
        label: String,
    },
    /// Try to recognise you, exactly as a login would, without logging in.
    Test {
        #[arg(long)]
        user: Option<String>,
    },
    /// List enrolled faces.
    List {
        #[arg(long)]
        user: Option<String>,
    },
    /// Confirm it's you, with your face or password, through the system's
    /// authentication dialog. Exit status 0 when confirmed. For scripts and
    /// applications ("verify it's you" before showing a secret).
    Verify {
        /// Shown in the dialog's details.
        #[arg(long)]
        reason: Option<String>,
    },
    /// Make KWallet open by itself at login, after face and password logins
    /// alike: its password becomes a random key that Facegate keeps sealed to
    /// this computer's TPM. Interactive; asks for your password.
    WalletSetup,
    /// Show the key that is your KWallet password (recovery; asks for your password).
    WalletSecret,
    /// Undo `wallet-setup` (change the wallet password back first).
    WalletUndo,
    /// Remove enrolled faces.
    Remove {
        #[arg(long)]
        user: Option<String>,
        /// Face id to remove; all faces when omitted.
        id: Option<u32>,
    },
}

/// The target user: `--user`, else the user who ran sudo, else the current user.
fn target_user(user: Option<String>) -> anyhow::Result<String> {
    user.or_else(|| std::env::var("SUDO_USER").ok().filter(|u| !u.is_empty()))
        .or_else(|| std::env::var("USER").ok())
        .context("cannot determine the user; pass --user")
}

fn request(req: &Request, timeout: Duration) -> anyhow::Result<Response> {
    let r = ipc::call(Path::new(ipc::DEFAULT_SOCKET), req, timeout)
        .context("cannot reach facegated (is it running? `systemctl status facegated`)")?;
    match r {
        Response::Denied { reason } | Response::Error { reason } => anyhow::bail!("{reason}"),
        other => Ok(other),
    }
}

fn enroll(user: Option<String>, label: String) -> anyhow::Result<()> {
    use std::io::Write as _;
    let user = target_user(user)?;
    println!("Enrolling {user}. Look at the camera; when asked, slowly move your head in a small circle.");
    let req = Request::Enroll { user: user.clone(), label, preview: false };
    // Long per-message timeout: polkit may be waiting for the password.
    let r = ipc::call_stream(Path::new(ipc::DEFAULT_SOCKET), &req, Duration::from_secs(120), |p| {
        if let Response::Progress { done, needed, hint, .. } = p {
            let bar: String = (0..*needed).map(|i| if i < *done { '#' } else { '.' }).collect();
            print!("\r[{bar}] {hint:<45}");
            let _ = std::io::stdout().flush();
        }
        true
    })
    .context("cannot reach facegated (is it running? `systemctl status facegated`)")?;
    println!();
    match r {
        Response::Enrolled { id, samples } => {
            println!("Enrolled face #{id} for {user} ({samples} samples).");
            Ok(())
        }
        Response::Unavailable { reason } | Response::Error { reason } | Response::Denied { reason } => {
            anyhow::bail!("{reason}")
        }
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

/// Brightness of the brightest of `n` frames (central half of the image).
fn scene_brightness(device: &Path, n: usize) -> std::io::Result<f32> {
    let mut cam = facegate_camera::capture::Camera::open(device)?;
    let mut best = 0f32;
    for _ in 0..n {
        let f = cam.frame()?;
        let c = f.crop((f.width / 4) as isize, (f.height / 4) as isize, f.width / 2, f.height / 2);
        best = best.max(c.mean());
    }
    Ok(best)
}

fn emitter_configure(device: Option<PathBuf>, out: &Path) -> anyhow::Result<()> {
    let cam = match device {
        Some(d) => facegate_camera::list_system()?
            .into_iter()
            .find(|c| c.device == d)
            .with_context(|| format!("{} is not a capture device", d.display()))?,
        None => facegate_camera::find_ir()?.context("no IR camera found (see `facegate devices`)")?,
    };
    println!(
        "Camera {} ({}) {}",
        cam.device.display(),
        cam.usb_id.as_deref().unwrap_or("no USB id"),
        cam.name
    );
    let node = cam.device.file_name().context("bad device path")?;
    let units =
        facegate_emitter::descriptor::for_video_node(&Path::new(facegate_camera::SYSFS_V4L).join(node))?;
    let dev = facegate_emitter::open(&cam.device)?;
    let controls = facegate_emitter::probe::probe(&dev, &units);
    let n: usize = controls.iter().map(|c| facegate_emitter::discover::candidates(c).len()).sum();
    println!(
        "{} controls, {n} candidate values. Sit in front of the camera; this takes about {} s.",
        controls.len(),
        n + 2
    );
    let outcome = facegate_emitter::discover::discover(
        &dev,
        &controls,
        || scene_brightness(&cam.device, 12),
        |t| {
            println!(
                "  unit {} selector {} {:?} -> brightness {:.0}",
                t.unit, t.selector, t.control, t.brightness
            )
        },
    )?;
    println!("Baseline brightness {:.0}", outcome.baseline);
    let Some(found) = outcome.found() else {
        anyhow::bail!(
            "no control made the image clearly brighter. The emitter may already be on (check `facegate test`), \
             or it needs a multi-byte value; please open a hardware report."
        );
    };
    let cfg = EmitterConfig {
        usb_id: cam.usb_id.clone(),
        device: Some(cam.device.clone()),
        unit: found.unit,
        selector: found.selector,
        control: found.control.clone(),
    };
    cfg.apply_to(&cam.device)?;
    std::fs::create_dir_all(out)?;
    let name = cam.usb_id.as_deref().unwrap_or("camera").replace(':', "-");
    let path = out.join(format!("{name}.toml"));
    let text = format!(
        "# {} - found by `facegate emitter-configure` (brightness {:.0} -> {:.0})\n{}",
        cam.name,
        outcome.baseline,
        found.brightness,
        toml::to_string(&cfg)?
    );
    std::fs::write(&path, text).with_context(|| format!("writing {} (run with sudo)", path.display()))?;
    println!(
        "Emitter on: unit {} selector {} {:?}. Saved to {}",
        cfg.unit,
        cfg.selector,
        cfg.control,
        path.display()
    );
    Ok(())
}

/// Ask the daemon for the wallet secret (polkit asks for the password).
fn wallet_secret() -> anyhow::Result<String> {
    let user = target_user(None)?;
    // Long timeout: polkit waits for the password.
    match request(&Request::WalletSecret { user }, Duration::from_secs(120))? {
        Response::Secret { secret } => Ok(secret.0),
        Response::Unavailable { reason } => anyhow::bail!("{reason}"),
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

fn ask(question: &str) -> bool {
    use std::io::Write as _;
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).is_ok() && matches!(line.trim(), "y" | "Y" | "yes")
}

fn run_ok(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program).args(args).status().is_ok_and(|s| s.success())
}

fn wallet_setup() -> anyhow::Result<()> {
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    let salt = Path::new(&home).join(".local/share/kwalletd/kdewallet.salt");
    anyhow::ensure!(
        salt.exists(),
        "no PAM-unlocked KWallet found ({}); log in once with your password first",
        salt.display()
    );
    println!(
        "Your wallet's password will become a random key that Facegate keeps sealed to this\n\
         computer's TPM. At every login (face or password) Facegate hands it to KWallet, so\n\
         the wallet opens by itself.\n"
    );
    let secret = wallet_secret()?;
    let copied = run_ok("wl-copy", &[&secret]);
    println!("New wallet password (keep a copy somewhere safe; `facegate wallet-secret` shows it again):\n");
    println!("    {secret}\n");
    println!(
        "A KWallet dialog opens now. Enter your current wallet password, then {} the key above\n\
         as the new password (twice).",
        if copied { "paste (Ctrl+V)" } else { "type" }
    );
    let args = [
        "org.kde.kwalletd6",
        "/modules/kwalletd6",
        "org.kde.KWallet.changePassword",
        "kdewallet",
        "0",
        "facegate",
    ];
    if !run_ok("qdbus6", &args) {
        println!("(Could not open the dialog; use KWallet Manager → Change Password.)");
    }
    let changed = ask("Did KWallet accept the new password?");
    if copied {
        run_ok("wl-copy", &["--clear"]);
    }
    anyhow::ensure!(changed, "nothing changed; run `facegate wallet-setup` again when ready");
    anyhow::ensure!(
        run_ok("pkexec", &["/usr/bin/facegate-pam", "wallet-enable"]),
        "could not update the login PAM stack (facegate-pam wallet-enable)"
    );
    println!("Done. From the next login on, KWallet opens by itself.");
    Ok(())
}

fn wallet_undo() -> anyhow::Result<()> {
    println!(
        "First change the wallet password back to your login password (KWallet Manager →\n\
         Change Password; `facegate wallet-secret` shows the current one)."
    );
    anyhow::ensure!(ask("Done that?"), "nothing changed");
    anyhow::ensure!(
        run_ok("pkexec", &["/usr/bin/facegate-pam", "wallet-disable"]),
        "facegate-pam wallet-disable failed"
    );
    println!("Done. KWallet opens with your login password again (password logins only).");
    Ok(())
}

const VERIFY_ACTION: &str = "io.github.blipblopblopblop.facegate.verify";

/// polkit subject for this process: `pid,start-time` (start time from /proc,
/// so a recycled pid cannot inherit the answer).
fn polkit_subject() -> String {
    let pid = std::process::id();
    let start = std::fs::read_to_string("/proc/self/stat").ok().and_then(|stat| {
        // Field 22; the command name (field 2) may contain spaces, so count after its ')'.
        let rest = &stat[stat.rfind(')')? + 2..];
        rest.split_whitespace().nth(19).map(str::to_owned)
    });
    start.map_or_else(|| pid.to_string(), |t| format!("{pid},{t}"))
}

fn verify(reason: Option<&str>) -> anyhow::Result<()> {
    let mut cmd = std::process::Command::new("pkcheck");
    cmd.args(["--action-id", VERIFY_ACTION, "--process", &polkit_subject(), "--allow-user-interaction"]);
    if let Some(r) = reason {
        cmd.args(["--detail", "reason", r]);
    }
    let status = cmd.status().context("cannot run pkcheck (is polkit installed?)")?;
    match status.code() {
        Some(0) => {
            println!("Confirmed.");
            Ok(())
        }
        Some(2) => anyhow::bail!("cancelled"),
        _ => anyhow::bail!("not confirmed"),
    }
}

fn test(user: Option<String>) -> anyhow::Result<()> {
    let user = target_user(user)?;
    println!("Looking for {user}...");
    let started = std::time::Instant::now();
    let r =
        request(&Request::Authenticate { user, service: "facegate-test".into() }, Duration::from_secs(40))?;
    let took = started.elapsed();
    match r {
        Response::Success { similarity } => {
            println!("Recognised (similarity {similarity:.3}) in {took:.2?}.");
            Ok(())
        }
        Response::Failure { reason } => anyhow::bail!("not recognised: {reason}"),
        Response::NotEnrolled => anyhow::bail!("no face enrolled; run `sudo facegate enroll`"),
        Response::Unavailable { reason } => anyhow::bail!("unavailable: {reason}"),
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

fn list(user: Option<String>) -> anyhow::Result<()> {
    let user = target_user(user)?;
    match request(&Request::List { user: user.clone() }, Duration::from_secs(5))? {
        Response::Faces { faces } if faces.is_empty() => println!("No faces enrolled for {user}."),
        Response::Faces { faces } => {
            for f in faces {
                println!("#{:<3} {:<20} {} samples, created {}", f.id, f.label, f.samples, f.created);
            }
        }
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
    Ok(())
}

fn remove(user: Option<String>, id: Option<u32>) -> anyhow::Result<()> {
    let user = target_user(user)?;
    match request(&Request::Remove { user: user.clone(), id }, Duration::from_secs(5))? {
        Response::Removed { count } => println!("Removed {count} face record(s) for {user}."),
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
    Ok(())
}

fn devices(json: bool) -> anyhow::Result<()> {
    let cams = facegate_camera::list_system()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&cams)?);
        return Ok(());
    }
    if cams.is_empty() {
        println!("No video devices found.");
    }
    for c in &cams {
        let kind = match c.kind {
            SensorKind::Infrared => "IR",
            SensorKind::Rgb => "RGB",
            SensorKind::Unknown => "?",
        };
        println!(
            "{:<14} {:<4} {:<10} {:<12} {}",
            c.device.display(),
            kind,
            c.usb_id.as_deref().unwrap_or("-"),
            c.formats.join(","),
            c.name
        );
    }
    Ok(())
}

fn ping() -> anyhow::Result<Response> {
    Ok(ipc::call(Path::new(ipc::DEFAULT_SOCKET), &Request::Ping, Duration::from_secs(2))?)
}

fn status() -> anyhow::Result<()> {
    match ping()? {
        Response::Pong { protocol, version } => {
            println!("facegated {version} is running (protocol {protocol})");
            Ok(())
        }
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

fn check_config(path: &Path) -> anyhow::Result<()> {
    Config::load(path)?;
    println!("{}: OK", path.display());
    Ok(())
}

fn emitter_apply(file: &Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let cfg: EmitterConfig = toml::from_str(&text)?;
    let device = match (&cfg.device, &cfg.usb_id) {
        (Some(d), _) => d.clone(),
        (None, Some(id)) => {
            facegate_camera::list_system()?
                .into_iter()
                .find(|c| c.usb_id.as_deref() == Some(id.as_str()) && c.kind == SensorKind::Infrared)
                .with_context(|| format!("no IR camera with USB id {id}"))?
                .device
        }
        (None, None) => anyhow::bail!("config needs `device` or `usb_id`"),
    };
    cfg.apply_to(&device)?;
    println!("Emitter control written to {}", device.display());
    Ok(())
}

fn hex(v: &Option<Vec<u8>>) -> String {
    v.as_ref().map_or("-".into(), |b| b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" "))
}

fn emitter_probe(device: &Path) -> anyhow::Result<()> {
    let node = device.file_name().context("device path has no file name")?;
    let sysfs = Path::new(facegate_camera::SYSFS_V4L).join(node);
    let units = facegate_emitter::descriptor::for_video_node(&sysfs)
        .with_context(|| format!("reading USB descriptors for {}", device.display()))?;
    if units.is_empty() {
        println!("{} has no UVC extension units.", device.display());
        return Ok(());
    }
    let dev = facegate_emitter::open(device)?;
    for c in facegate_emitter::probe::probe(&dev, &units) {
        println!(
            "unit {:>2} selector {:>2} len {:>2} {} guid {}\n  cur [{}]\n  min [{}]\n  max [{}]\n  res [{}]\n  def [{}]",
            c.unit,
            c.selector,
            c.len,
            if c.settable() { "rw" } else { "ro" },
            c.guid,
            hex(&c.cur),
            hex(&c.min),
            hex(&c.max),
            hex(&c.res),
            hex(&c.def)
        );
    }
    Ok(())
}

fn doctor() -> bool {
    let mut ok = true;
    let mut report = |good: bool, what: &str, detail: String| {
        println!("[{}] {what}: {detail}", if good { " OK " } else { "FAIL" });
        ok &= good;
    };

    match facegate_camera::list_system() {
        Ok(cams) => {
            let ir = cams.iter().filter(|c| c.kind == SensorKind::Infrared).count();
            report(!cams.is_empty(), "cameras", format!("{} found, {ir} look like IR", cams.len()));
        }
        Err(e) => report(false, "cameras", e.to_string()),
    }
    match Config::load(Path::new(facegate_core::DEFAULT_CONFIG_PATH)) {
        Ok(_) => report(true, "config", facegate_core::DEFAULT_CONFIG_PATH.into()),
        Err(e) => report(false, "config", e.to_string()),
    }
    match ping() {
        Ok(Response::Pong { version, .. }) => report(true, "daemon", format!("facegated {version}")),
        Ok(other) => report(false, "daemon", format!("unexpected reply {other:?}")),
        Err(e) => report(false, "daemon", e.to_string()),
    }
    let module =
        ["/usr/lib/security", "/lib/security", "/usr/lib64/security", "/usr/lib/x86_64-linux-gnu/security"]
            .iter()
            .map(|d| Path::new(d).join("pam_facegate.so"))
            .find(|p| p.exists());
    match module {
        Some(p) => report(true, "PAM module", p.display().to_string()),
        None => report(false, "PAM module", "pam_facegate.so not installed".into()),
    }
    ok
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Devices { json } => devices(json),
        Command::Status => status(),
        Command::CheckConfig { path } => check_config(&path),
        Command::EmitterApply { file } => emitter_apply(&file),
        Command::EmitterProbe { device } => emitter_probe(&device),
        Command::EmitterConfigure { device, out } => emitter_configure(device, &out),
        Command::Doctor => {
            return if doctor() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Command::Enroll { user, label } => enroll(user, label),
        Command::Test { user } => test(user),
        Command::List { user } => list(user),
        Command::Remove { user, id } => remove(user, id),
        Command::Verify { reason } => verify(reason.as_deref()),
        Command::WalletSetup => wallet_setup(),
        Command::WalletSecret => wallet_secret().map(|s| println!("{s}")),
        Command::WalletUndo => wallet_undo(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("facegate: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn polkit_subject_has_start_time() {
        let s = polkit_subject();
        let (pid, start) = s.split_once(',').expect("pid,start-time");
        assert_eq!(pid, std::process::id().to_string());
        assert!(start.parse::<u64>().unwrap() > 0);
    }
}
