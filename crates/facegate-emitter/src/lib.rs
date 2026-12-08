//! IR emitter control.
//!
//! Many laptop IR cameras ship with the emitter (the IR flood light) switched
//! off, because Windows Hello turns it on through a vendor-specific UVC
//! *extension unit* (XU) control. Linux can send the same control through the
//! `UVCIOC_CTRL_QUERY` ioctl of the `uvcvideo` driver. This is the technique
//! pioneered by `linux-enable-ir-emitter`; Facegate reimplements it in Rust.
//!
//! * [`uvc`]: the ioctl layer.
//! * [`descriptor`]: find a camera's extension units from its USB descriptors.
//! * [`probe`]: read every advertised control (length, flags, min/max/current).
//! * [`discover`]: automatic search for the control value that turns the emitter on.
//! * [`database`]: the built-in hardware database (`hardware/devices.toml`).
//! * [`EmitterConfig`]: a known-good setting, persisted and applied before capture.

pub mod database;
pub mod descriptor;
pub mod discover;
pub mod probe;
pub mod uvc;

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Errors from emitter control.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot open {path}: {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("UVC query failed on {path} (unit {unit}, selector {selector}): {source}")]
    Query {
        path: PathBuf,
        unit: u8,
        selector: u8,
        #[source]
        source: std::io::Error,
    },
    #[error("control length mismatch: device reports {device} bytes, config has {config}")]
    Length { device: u16, config: usize },
}

/// A known-good emitter setting for one camera. Stored in
/// `/etc/facegate/emitters/<vendor>-<product>.toml` and shared via `hardware/devices.toml`.
///
/// A config matches a camera by `usb_id` (stable across reboots) or, failing
/// that, by `device` path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmitterConfig {
    /// USB `vendor:product`, e.g. `0c45:674c`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_id: Option<String>,
    /// Video node, e.g. `/dev/video2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<PathBuf>,
    /// UVC extension unit id.
    pub unit: u8,
    /// Control selector within the unit.
    pub selector: u8,
    /// Bytes to write with `SET_CUR` to switch the emitter on.
    pub control: Vec<u8>,
}

impl EmitterConfig {
    /// Whether this config is meant for the camera at `device` with `usb_id`.
    pub fn matches(&self, device: &Path, usb_id: Option<&str>) -> bool {
        match (&self.usb_id, usb_id) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => self.device.as_deref() == Some(device),
        }
    }

    /// Switch the emitter on using the configured device path.
    pub fn apply(&self) -> Result<(), Error> {
        let device = self.device.as_deref().ok_or_else(|| Error::Open {
            path: PathBuf::new(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "config has no device; use apply_to",
            ),
        })?;
        self.apply_to(device)
    }

    /// Switch the emitter on by writing `control` to the XU control of `device`.
    pub fn apply_to(&self, device: &Path) -> Result<(), Error> {
        let file = open(device)?;
        let query_err = |source| Error::Query {
            path: device.to_path_buf(),
            unit: self.unit,
            selector: self.selector,
            source,
        };

        let len = uvc::get_len(&file, self.unit, self.selector).map_err(query_err)?;
        if usize::from(len) != self.control.len() {
            return Err(Error::Length { device: len, config: self.control.len() });
        }
        let mut data = self.control.clone();
        uvc::query(&file, self.unit, self.selector, uvc::Query::SetCur, &mut data).map_err(query_err)
    }
}

/// Open a video node read-write, as `UVCIOC_CTRL_QUERY` requires.
pub fn open(path: &Path) -> Result<std::fs::File, Error> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|source| Error::Open { path: path.to_path_buf(), source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip() {
        let text =
            "device = \"/dev/video2\"\nunit = 14\nselector = 6\ncontrol = [1, 3, 3, 0, 0, 0, 0, 0, 0]\n";
        let cfg: EmitterConfig = toml::from_str(text).unwrap();
        assert_eq!(cfg.unit, 14);
        assert_eq!(cfg.control.len(), 9);
    }

    #[test]
    fn apply_on_missing_device_reports_open_error() {
        let cfg = EmitterConfig {
            usb_id: None,
            device: Some("/nonexistent/video99".into()),
            unit: 1,
            selector: 1,
            control: vec![1],
        };
        assert!(matches!(cfg.apply(), Err(Error::Open { .. })));
    }

    #[test]
    fn matching_prefers_usb_id() {
        let cfg = EmitterConfig {
            usb_id: Some("0C45:674C".into()),
            device: Some("/dev/video2".into()),
            unit: 4,
            selector: 6,
            control: vec![1],
        };
        assert!(cfg.matches(Path::new("/dev/video4"), Some("0c45:674c")));
        assert!(!cfg.matches(Path::new("/dev/video2"), Some("1234:5678")));
        let path_only = EmitterConfig { usb_id: None, ..cfg };
        assert!(path_only.matches(Path::new("/dev/video2"), Some("1234:5678")));
    }
}
