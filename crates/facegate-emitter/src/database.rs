//! The hardware database compiled into Facegate (`hardware/devices.toml`).

use serde::Deserialize;

use crate::EmitterConfig;

const DATABASE: &str = include_str!("../../../hardware/devices.toml");

/// One camera model in the database.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub usb_id: String,
    pub name: String,
    pub machines: Vec<String>,
    pub ir: bool,
    pub emitter: Option<Emitter>,
    pub status: String,
    pub reported: String,
}

/// Emitter control of a database entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emitter {
    pub unit: u8,
    pub selector: u8,
    pub control: Vec<u8>,
}

#[derive(Debug, Deserialize)]
struct Database {
    #[serde(default)]
    device: Vec<Device>,
}

/// All entries. Panics only if the compiled-in file is invalid, which a unit test rules out.
pub fn devices() -> Vec<Device> {
    toml::from_str::<Database>(DATABASE).expect("hardware/devices.toml is valid").device
}

/// Emitter configuration for a verified camera model, if the database has one.
pub fn emitter_for(usb_id: &str) -> Option<EmitterConfig> {
    devices().into_iter().find(|d| d.usb_id.eq_ignore_ascii_case(usb_id) && d.status == "verified").and_then(
        |d| {
            d.emitter.map(|e| EmitterConfig {
                usb_id: Some(d.usb_id),
                device: None,
                unit: e.unit,
                selector: e.selector,
                control: e.control,
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_is_valid() {
        let all = devices();
        for d in &all {
            assert!(d.usb_id.len() == 9 && d.usb_id.as_bytes()[4] == b':', "bad usb_id {}", d.usb_id);
            assert!(
                ["verified", "partial", "broken"].contains(&d.status.as_str()),
                "bad status {}",
                d.status
            );
            assert!(!d.machines.is_empty());
        }
        assert!(emitter_for("0c45:674c").is_some());
        assert!(emitter_for("ffff:ffff").is_none());
    }
}
