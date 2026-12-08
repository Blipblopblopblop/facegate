//! Read the state of every extension-unit control of a camera.

use std::fs::File;

use serde::Serialize;

use crate::descriptor::ExtensionUnit;
use crate::uvc::{self, Query};

/// `GET_INFO` bit: control supports `GET`.
pub const INFO_GET: u8 = 0x01;
/// `GET_INFO` bit: control supports `SET`.
pub const INFO_SET: u8 = 0x02;

/// Snapshot of one XU control. Values the device refused to report are `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Control {
    pub unit: u8,
    pub selector: u8,
    pub guid: String,
    pub len: u16,
    pub info: Option<u8>,
    pub cur: Option<Vec<u8>>,
    pub min: Option<Vec<u8>>,
    pub max: Option<Vec<u8>>,
    pub res: Option<Vec<u8>>,
    pub def: Option<Vec<u8>>,
}

impl Control {
    pub fn settable(&self) -> bool {
        self.info.is_some_and(|i| i & INFO_SET != 0)
    }
}

fn get(dev: &File, unit: u8, selector: u8, q: Query, len: u16) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; usize::from(len)];
    uvc::query(dev, unit, selector, q, &mut buf).ok().map(|()| buf)
}

/// Probe all advertised controls of `units` on an open device.
pub fn probe(dev: &File, units: &[ExtensionUnit]) -> Vec<Control> {
    let mut out = Vec::new();
    for u in units {
        for &selector in &u.selectors {
            let Ok(len) = uvc::get_len(dev, u.unit, selector) else { continue };
            if len == 0 {
                continue;
            }
            let info = get(dev, u.unit, selector, Query::GetInfo, 1).map(|b| b[0]);
            out.push(Control {
                unit: u.unit,
                selector,
                guid: u.guid.to_string(),
                len,
                info,
                cur: get(dev, u.unit, selector, Query::GetCur, len),
                min: get(dev, u.unit, selector, Query::GetMin, len),
                max: get(dev, u.unit, selector, Query::GetMax, len),
                res: get(dev, u.unit, selector, Query::GetRes, len),
                def: get(dev, u.unit, selector, Query::GetDef, len),
            });
        }
    }
    out
}
