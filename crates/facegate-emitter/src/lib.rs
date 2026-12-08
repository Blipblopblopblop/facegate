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
//! * [`EmitterConfig`]: a known-good setting, persisted and applied before capture.

pub mod descriptor;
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
/// `/etc/facegate/emitters/<usb-id>.toml` and shared via `hardware/devices.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmitterConfig {
    /// Video node, e.g. `/dev/video2`.
    pub device: PathBuf,
    /// UVC extension unit id.
    pub unit: u8,
    /// Control selector within the unit.
    pub selector: u8,
    /// Bytes to write with `SET_CUR` to switch the emitter on.
    pub control: Vec<u8>,
}

impl EmitterConfig {
    /// Switch the emitter on by writing `control` to the XU control.
    pub fn apply(&self) -> Result<(), Error> {
        let file = open(&self.device)?;
        let query_err = |source| Error::Query {
            path: self.device.clone(),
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
        let cfg =
            EmitterConfig { device: "/nonexistent/video99".into(), unit: 1, selector: 1, control: vec![1] };
        assert!(matches!(cfg.apply(), Err(Error::Open { .. })));
    }
}
