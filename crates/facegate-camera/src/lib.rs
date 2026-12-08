//! Camera discovery and V4L2 frame capture.
//!
//! Discovery reads `/sys/class/video4linux` and then asks each node which
//! capture formats it offers: a node that streams 8-bit grayscale (`GREY`) is
//! an IR camera. Name heuristics are only the fallback for nodes that cannot be
//! opened (e.g. busy or no permission).

pub mod capture;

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
    /// Capture formats (FourCC) offered by the node; empty if it could not be opened.
    pub formats: Vec<String>,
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

/// Capture formats of a video node, or `None` if it cannot be opened.
pub fn capture_formats(device: &Path) -> Option<Vec<String>> {
    use v4l::video::Capture as _;
    let dev = v4l::Device::with_path(device).ok()?;
    let formats = dev.enum_formats().unwrap_or_default();
    Some(formats.into_iter().filter_map(|d| d.fourcc.str().ok().map(str::to_owned)).collect())
}

/// List capture nodes under [`SYSFS_V4L`], probing their formats.
pub fn list_system() -> io::Result<Vec<Camera>> {
    list(Path::new(SYSFS_V4L), true)
}

/// The first infrared camera, if any.
pub fn find_ir() -> io::Result<Option<Camera>> {
    Ok(list_system()?.into_iter().find(|c| c.kind == SensorKind::Infrared))
}

/// List video nodes under `sysfs_root`, sorted by device path. With
/// `probe_formats`, each `/dev` node is opened to read its capture formats.
pub fn list(sysfs_root: &Path, probe_formats: bool) -> io::Result<Vec<Camera>> {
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
        let device = Path::new("/dev").join(node);
        let formats = if probe_formats { capture_formats(&device) } else { None };
        // Metadata nodes have no capture formats: skip them when we could look.
        if formats.as_ref().is_some_and(Vec::is_empty) {
            continue;
        }
        let kind = match &formats {
            Some(f) if f.iter().any(|f| f == "GREY") => SensorKind::Infrared,
            Some(_) if classify(&name) == SensorKind::Infrared => SensorKind::Infrared,
            Some(_) => SensorKind::Rgb,
            None => classify(&name),
        };
        cams.push(Camera { device, kind, formats: formats.unwrap_or_default(), usb_id: usb_id(&path), name });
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
        let cams = list(&root, false).unwrap();
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(cams.len(), 2);
        assert_eq!(cams[0].device, Path::new("/dev/video0"));
        assert_eq!(cams[0].kind, SensorKind::Rgb);
        assert_eq!(cams[1].kind, SensorKind::Infrared);
        assert_eq!(cams[1].usb_id, None);
    }

    #[test]
    fn missing_sysfs_is_empty() {
        assert!(list(Path::new("/nonexistent/facegate"), false).unwrap().is_empty());
    }
}
