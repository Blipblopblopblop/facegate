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
    /// Show the IR emitter (UVC extension unit) controls of a camera.
    EmitterProbe {
        /// Video node, e.g. /dev/video2.
        device: PathBuf,
    },
    /// Check cameras, configuration, daemon and PAM module installation.
    Doctor,
    /// Enrol a new face (run with sudo). Defaults to the user who ran sudo.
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
    let user = target_user(user)?;
    println!(
        "Enrolling {user}: look at the camera and slowly move your head a little (left, right, up, down)..."
    );
    match request(&Request::Enroll { user: user.clone(), label }, Duration::from_secs(30))? {
        Response::Enrolled { id, samples } => {
            println!("Enrolled face #{id} for {user} ({samples} samples).");
            Ok(())
        }
        Response::Unavailable { reason } => anyhow::bail!("{reason}"),
        other => anyhow::bail!("unexpected reply: {other:?}"),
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
    cfg.apply()?;
    println!("Emitter control written to {}", cfg.device.display());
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
        Command::Doctor => {
            return if doctor() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Command::Enroll { user, label } => enroll(user, label),
        Command::Test { user } => test(user),
        Command::List { user } => list(user),
        Command::Remove { user, id } => remove(user, id),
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
}
