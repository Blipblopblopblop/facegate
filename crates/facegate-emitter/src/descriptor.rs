//! Find the UVC extension units that belong to a V4L2 video node by parsing
//! the raw USB descriptors that the kernel exposes in sysfs.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

const USB_DT_INTERFACE: u8 = 0x04;
const USB_DT_CS_INTERFACE: u8 = 0x24;
const USB_CLASS_VIDEO: u8 = 0x0E;
const UVC_SC_VIDEOCONTROL: u8 = 0x01;
const UVC_VC_EXTENSION_UNIT: u8 = 0x06;

/// A 16-byte UVC extension-unit GUID, as stored in the descriptor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Guid(pub [u8; 16]);

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The first three fields are little-endian, as in Windows GUIDs.
        let g = &self.0;
        write!(
            f,
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-",
            g[3], g[2], g[1], g[0], g[5], g[4], g[7], g[6], g[8], g[9]
        )?;
        g[10..].iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// One extension unit and the control selectors it advertises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionUnit {
    pub unit: u8,
    pub guid: Guid,
    /// Selectors whose bit is set in `bmControls` (bit n means selector n + 1).
    pub selectors: Vec<u8>,
}

/// Parse a USB configuration descriptor blob and return the extension units
/// of the VideoControl interface `interface`.
pub fn parse(descriptors: &[u8], interface: u8) -> Vec<ExtensionUnit> {
    let mut units = Vec::new();
    let mut in_target = false;
    let mut i = 0;
    while i + 2 <= descriptors.len() {
        let len = usize::from(descriptors[i]);
        if len < 2 || i + len > descriptors.len() {
            break;
        }
        let d = &descriptors[i..i + len];
        match d[1] {
            USB_DT_INTERFACE if len >= 9 => {
                in_target = d[2] == interface && d[5] == USB_CLASS_VIDEO && d[6] == UVC_SC_VIDEOCONTROL;
            }
            USB_DT_CS_INTERFACE if in_target && len >= 24 && d[2] == UVC_VC_EXTENSION_UNIT => {
                if let Some(u) = parse_xu(d) {
                    units.push(u);
                }
            }
            _ => {}
        }
        i += len;
    }
    units
}

fn parse_xu(d: &[u8]) -> Option<ExtensionUnit> {
    let unit = d[3];
    let guid = Guid(d[4..20].try_into().ok()?);
    let pins = usize::from(*d.get(21)?);
    let size = usize::from(*d.get(22 + pins)?);
    let bitmap = d.get(23 + pins..23 + pins + size)?;
    let selectors = bitmap
        .iter()
        .enumerate()
        .flat_map(|(byte, bits)| (0..8).filter(move |b| bits & (1 << b) != 0).map(move |b| byte * 8 + b + 1))
        .filter_map(|s| u8::try_from(s).ok())
        .collect();
    Some(ExtensionUnit { unit, guid, selectors })
}

/// Extension units of the USB interface behind a video node, e.g.
/// `/sys/class/video4linux/video2`.
pub fn for_video_node(sysfs_node: &Path) -> io::Result<Vec<ExtensionUnit>> {
    let iface_dir = fs::canonicalize(sysfs_node.join("device"))?;
    let iface = fs::read_to_string(iface_dir.join("bInterfaceNumber"))?;
    let iface =
        u8::from_str_radix(iface.trim(), 16).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let usb_dev = iface_dir.parent().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let blob = fs::read(usb_dev.join("descriptors"))?;
    Ok(parse(&blob, iface))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VideoControl interface 2 with one XU (unit 4, selectors 6 and 9), followed
    /// by a different interface whose XU must be ignored.
    fn sample() -> Vec<u8> {
        let mut v = vec![9, USB_DT_INTERFACE, 2, 0, 1, USB_CLASS_VIDEO, UVC_SC_VIDEOCONTROL, 0, 0];
        let guid =
            [0xdc, 0x95, 0x3f, 0x0f, 0x32, 0x26, 0x4e, 0x4c, 0x92, 0xc9, 0xa0, 0x47, 0x82, 0xf4, 0x3b, 0xc8];
        let mut xu = vec![0, USB_DT_CS_INTERFACE, UVC_VC_EXTENSION_UNIT, 4];
        xu.extend_from_slice(&guid);
        xu.extend_from_slice(&[16, 1, 3, 2, 0x20, 0x01, 0]);
        xu[0] = xu.len() as u8;
        v.extend_from_slice(&xu);
        v.extend_from_slice(&[9, USB_DT_INTERFACE, 3, 0, 1, USB_CLASS_VIDEO, 2, 0, 0]);
        let mut other = xu.clone();
        other[3] = 9;
        v.extend_from_slice(&other);
        v
    }

    #[test]
    fn finds_units_of_the_right_interface() {
        let units = parse(&sample(), 2);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].unit, 4);
        assert_eq!(units[0].selectors, vec![6, 9]);
        assert_eq!(units[0].guid.to_string(), "0f3f95dc-2632-4c4e-92c9-a04782f43bc8");
    }

    #[test]
    fn other_interfaces_and_garbage_are_ignored() {
        assert!(parse(&sample(), 0).is_empty());
        assert!(parse(&[0, 0, 0], 2).is_empty());
        assert!(parse(&[], 2).is_empty());
    }
}
