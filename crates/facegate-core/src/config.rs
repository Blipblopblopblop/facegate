//! System configuration (`/etc/facegate/facegate.toml`).
//!
//! Every field has a safe default so an empty file is a valid configuration.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Root of the configuration file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub core: CoreConfig,
    pub camera: CameraConfig,
    pub recognition: RecognitionConfig,
    pub security: SecurityConfig,
    pub privacy: PrivacyConfig,
    pub ui: UiConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CoreConfig {
    /// Master switch. When `false` the PAM module returns `PAM_IGNORE` immediately.
    pub enabled: bool,
    /// Show "Looking for your face…" style messages through PAM.
    pub show_messages: bool,
    /// Hard limit for one authentication attempt, in seconds.
    pub timeout_secs: u32,
    /// Refuse face authentication when the PAM session has a remote host (e.g. SSH).
    pub deny_remote: bool,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self { enabled: true, show_messages: true, timeout_secs: 4, deny_remote: true }
    }
}

/// Which kind of camera a deployment accepts. See `docs/SECURITY_MODEL.md` for the tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CameraPolicy {
    /// Tier A/B: infrared camera required (default).
    IrOnly,
    /// Tier C: also allow RGB-only webcams. Spoofable with a photo; opt-in only.
    AllowRgb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CameraConfig {
    /// Explicit device such as `/dev/video2`. `None` means auto-detect.
    pub device: Option<PathBuf>,
    pub policy: CameraPolicy,
    /// Try to switch on the IR emitter before capturing, using the controls in `emitter_dir`.
    pub enable_emitter: bool,
    /// Directory of emitter configurations (`*.toml`, see `facegate emitter-probe`).
    pub emitter_dir: PathBuf,
    /// Frames to discard after the stream starts (most IR cameras need none).
    pub warmup_frames: u32,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            device: None,
            policy: CameraPolicy::IrOnly,
            enable_emitter: true,
            emitter_dir: PathBuf::from("/etc/facegate/emitters"),
            warmup_frames: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RecognitionConfig {
    /// Directory holding the ONNX models.
    pub model_dir: PathBuf,
    /// Minimum cosine similarity (0.0 to 1.0) for a match. Higher means stricter.
    pub threshold: f32,
    /// Consecutive matching frames required before success.
    pub required_matches: u32,
}

impl Default for RecognitionConfig {
    fn default() -> Self {
        Self { model_dir: PathBuf::from("/usr/share/facegate/models"), threshold: 0.5, required_matches: 2 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SecurityConfig {
    /// Require the strobe liveness check: the face must be lit by the camera's
    /// own IR emitter in sync with capture. Cameras that do not strobe their
    /// emitter cannot pass it; set to `false` to allow them (weaker).
    pub require_liveness: bool,
    /// Failed face attempts before face auth is locked for the user.
    pub lockout_after: u32,
    /// Lockout duration in seconds. Typing the password also ends a lockout.
    pub lockout_secs: u32,
    /// Like Touch ID: after the daemon starts (boot, update) face authentication
    /// stays off for a user until they have typed their password once.
    pub password_after_boot: bool,
    /// Require the password again when it has not been used for this many
    /// hours (Touch ID uses 48). 0 disables the rule.
    pub password_interval_hours: u32,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            require_liveness: true,
            lockout_after: 5,
            lockout_secs: 300,
            password_after_boot: true,
            password_interval_hours: 48,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PrivacyConfig {
    /// Save a snapshot of failed attempts. Off by default: snapshots are biometric data.
    pub snapshot_failures: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    /// Accounts that run login-screen greeters. Their overlay is shown every
    /// account's authentication progress (never images), so the login screen
    /// can animate the face scan. Empty disables the overlay on login screens.
    pub greeter_users: Vec<String>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { greeter_users: ["plasmalogin", "sddm", "gdm", "lightdm"].map(String::from).to_vec() }
    }
}

impl Config {
    /// Parse a configuration from TOML text and validate it.
    pub fn from_toml(text: &str, origin: &Path) -> Result<Self> {
        let cfg: Config =
            toml::from_str(text).map_err(|source| Error::Config { path: origin.to_path_buf(), source })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Load a configuration file. A missing file yields the defaults.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text, path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Io { path: path.to_path_buf(), source }),
        }
    }

    /// Check value ranges that serde cannot express.
    pub fn validate(&self) -> Result<()> {
        let t = self.recognition.threshold;
        if !(0.0..=1.0).contains(&t) || t.is_nan() {
            return Err(Error::Invalid(format!("recognition.threshold must be in 0.0..=1.0, got {t}")));
        }
        if self.recognition.required_matches == 0 {
            return Err(Error::Invalid("recognition.required_matches must be at least 1".into()));
        }
        if !(1..=30).contains(&self.core.timeout_secs) {
            return Err(Error::Invalid("core.timeout_secs must be in 1..=30".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let cfg = Config::from_toml("", Path::new("test")).unwrap();
        assert_eq!(cfg, Config::default());
        assert_eq!(cfg.camera.policy, CameraPolicy::IrOnly);
        assert!(cfg.core.deny_remote);
    }

    #[test]
    fn partial_override() {
        let cfg = Config::from_toml(
            "[recognition]\nthreshold = 0.7\n[camera]\npolicy = \"allow-rgb\"\n",
            Path::new("test"),
        )
        .unwrap();
        assert_eq!(cfg.recognition.threshold, 0.7);
        assert_eq!(cfg.recognition.required_matches, 2);
        assert_eq!(cfg.camera.policy, CameraPolicy::AllowRgb);
    }

    #[test]
    fn rejects_unknown_keys_and_bad_ranges() {
        assert!(Config::from_toml("[core]\nbogus = 1\n", Path::new("t")).is_err());
        assert!(Config::from_toml("[recognition]\nthreshold = 1.5\n", Path::new("t")).is_err());
        assert!(Config::from_toml("[core]\ntimeout_secs = 0\n", Path::new("t")).is_err());
    }

    #[test]
    fn shipped_example_config_is_valid() {
        let text = include_str!("../../../packaging/config/facegate.toml");
        Config::from_toml(text, Path::new("facegate.toml")).unwrap();
    }
}
