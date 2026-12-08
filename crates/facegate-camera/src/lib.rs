//! Camera discovery and (from milestone M1) V4L2 frame capture.
//!
//! Discovery reads `/sys/class/video4linux`, so it needs no device access and
//! works for unprivileged users. Classification as IR is a heuristic at this
//! stage; M1 replaces it with a V4L2 format probe (`GREY`/`Y8`/`Y16` capture
//! formats) plus the hardware database in `hardware/devices.toml`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Default sysfs root for V4L2 devices.
pub const SYSFS_V4L: &str = "/sys/class/video4linux";

/// What kind of sensor a video node appears to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SensorKind {
    Infrared,
    Rgb,
    Unknown,
}

/// A V4L2 video node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Camera {
    /// e.g. `/dev/video2`
    pub device: PathBuf,
    /// Driver-reported name, e.g. `Integrated I: Integrated Webcam`.
    pub name: String,
    /// USB `vendor:product` when the camera is on USB, e.g. `0bda:5634`.
    pub usb_id: Option<String>,
    pub kind: SensorKind,
}

/// Guess the sensor kind from the driver name.
pub fn classify(name: &str) -> SensorKind {
    let n = name.to_ascii_lowercase();
    if n.contains("infrared") || n.contains(" ir ") || n.ends_with(" ir") || n.contains("ir camera") {
        SensorKind::Infrared
    } else if n.contains("camera") || n.contains("webcam") || n.contains("uvc") {
        SensorKind::Rgb
    } else {
        SensorKind::Unknown
    }
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Find the USB `idVendor:idProduct` by walking up from the video node's `device` link.
fn usb_id(node: &Path) -> Option<String> {
    let mut dir = fs::canonicalize(node.join("device")).ok()?;
    for _ in 0..4 {
        if let (Some(v), Some(p)) =
            (read_trimmed(&dir.join("idVendor")), read_trimmed(&dir.join("idProduct")))
        {
            return Some(format!("{v}:{p}"));
        }
        dir = dir.parent()?.to_path_buf();
    }
    None
}

/// List video nodes under `sysfs_root` (normally [`SYSFS_V4L`]), sorted by device path.
pub fn list(sysfs_root: &Path) -> io::Result<Vec<Camera>> {
    let entries = match fs::read_dir(sysfs_root) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut cams = Vec::new();
    for entry in entries {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(node) = file_name.to_str().filter(|n| n.starts_with("video")) else { continue };
        let path = entry.path();
        let name = read_trimmed(&path.join("name")).unwrap_or_default();
        cams.push(Camera {
            device: Path::new("/dev").join(node),
            kind: classify(&name),
            usb_id: usb_id(&path),
            name,
        });
    }
    cams.sort_by(|a, b| a.device.cmp(&b.device));
    Ok(cams)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        assert_eq!(classify("Integrated I: Integrated Webcam IR"), SensorKind::Infrared);
        assert_eq!(classify("HD User Facing: Infrared Camera"), SensorKind::Infrared);
        assert_eq!(classify("Integrated Camera: Integrated C"), SensorKind::Rgb);
        assert_eq!(classify("Firmware Loader"), SensorKind::Unknown);
        // "ir" inside a word must not count.
        assert_eq!(classify("Mirror Device"), SensorKind::Unknown);
    }

    #[test]
    fn lists_fake_sysfs() {
        let root = std::env::temp_dir().join(format!("facegate-sysfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (node, name) in [("video2", "Webcam IR"), ("video0", "Integrated Camera"), ("vbi0", "x")] {
            fs::create_dir_all(root.join(node)).unwrap();
            fs::write(root.join(node).join("name"), format!("{name}\n")).unwrap();
        }
        let cams = list(&root).unwrap();
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(cams.len(), 2);
        assert_eq!(cams[0].device, Path::new("/dev/video0"));
        assert_eq!(cams[0].kind, SensorKind::Rgb);
        assert_eq!(cams[1].kind, SensorKind::Infrared);
        assert_eq!(cams[1].usb_id, None);
    }

    #[test]
    fn missing_sysfs_is_empty() {
        assert!(list(Path::new("/nonexistent/facegate")).unwrap().is_empty());
    }
}
