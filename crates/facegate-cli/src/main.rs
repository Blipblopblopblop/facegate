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
    /// Check cameras, configuration, daemon and PAM module installation.
    Doctor,
    /// Enrol a new face for a user (milestone M2).
    Enroll {
        #[arg(long)]
        user: Option<String>,
        #[arg(long, default_value = "default")]
        label: String,
    },
    /// Try to recognise the current user without authenticating (milestone M2).
    Test,
    /// Remove enrolled faces (milestone M2).
    Remove {
        #[arg(long)]
        user: Option<String>,
        /// Face id to remove; all faces when omitted.
        id: Option<u32>,
    },
}

fn devices(json: bool) -> anyhow::Result<()> {
    let cams = facegate_camera::list(Path::new(facegate_camera::SYSFS_V4L))?;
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
            "{:<14} {:<4} {:<10} {}",
            c.device.display(),
            kind,
            c.usb_id.as_deref().unwrap_or("-"),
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

fn doctor() -> bool {
    let mut ok = true;
    let mut report = |good: bool, what: &str, detail: String| {
        println!("[{}] {what}: {detail}", if good { " OK " } else { "FAIL" });
        ok &= good;
    };

    match facegate_camera::list(Path::new(facegate_camera::SYSFS_V4L)) {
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
        Command::Doctor => {
            return if doctor() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Command::Enroll { .. } | Command::Test | Command::Remove { .. } => {
            eprintln!("facegate: this command arrives in milestone M2 (see docs/PLAN.md)");
            return ExitCode::from(2);
        }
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
