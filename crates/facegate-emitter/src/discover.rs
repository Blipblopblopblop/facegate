//! Automatic emitter discovery.
//!
//! For every settable extension-unit control, change one byte at a time
//! within the range the device reports (`GET_MIN`..=`GET_MAX`), measure the
//! image brightness and keep the value that lights the scene up the most.
//! Every control is restored to its original value unless it was chosen.

use std::fs::File;

use crate::probe::Control;
use crate::uvc::{self, Query};

/// Controls longer than this are skipped (emitter controls are short).
const MAX_LEN: u16 = 32;
/// Values tried per byte at most.
const MAX_VALUES_PER_BYTE: usize = 16;

/// A candidate value and the brightness it produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    pub unit: u8,
    pub selector: u8,
    pub control: Vec<u8>,
    pub brightness: f32,
}

/// Result of a discovery run.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub baseline: f32,
    pub best: Option<Trial>,
    pub trials: Vec<Trial>,
}

impl Outcome {
    /// A trial counts as "emitter on" if it brightens the scene clearly.
    pub fn found(&self) -> Option<&Trial> {
        self.best
            .as_ref()
            .filter(|t| t.brightness >= self.baseline * 1.5 && t.brightness >= self.baseline + 20.0)
    }
}

/// Candidate values for one control: the current value with one byte changed.
pub fn candidates(c: &Control) -> Vec<Vec<u8>> {
    let (Some(cur), Some(min), Some(max)) = (&c.cur, &c.min, &c.max) else { return Vec::new() };
    if c.len > MAX_LEN || !c.settable() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..cur.len().min(min.len()).min(max.len()) {
        let (lo, hi) = (min[i].min(max[i]), min[i].max(max[i]));
        for v in (lo..=hi).take(MAX_VALUES_PER_BYTE) {
            if v != cur[i] {
                let mut cand = cur.clone();
                cand[i] = v;
                out.push(cand);
            }
        }
    }
    if max != cur && !out.contains(max) {
        out.push(max.clone());
    }
    out
}

fn set(dev: &File, unit: u8, selector: u8, value: &[u8]) -> std::io::Result<()> {
    let mut v = value.to_vec();
    uvc::query(dev, unit, selector, Query::SetCur, &mut v)
}

/// Try every candidate of every control. `measure` must capture a few frames
/// and return the scene brightness (e.g. the brightest frame's mean).
/// `progress` is called after each trial.
pub fn discover(
    dev: &File,
    controls: &[Control],
    mut measure: impl FnMut() -> std::io::Result<f32>,
    mut progress: impl FnMut(&Trial),
) -> std::io::Result<Outcome> {
    let baseline = measure()?;
    let mut trials = Vec::new();
    let mut best: Option<Trial> = None;
    for c in controls {
        let Some(original) = c.cur.clone() else { continue };
        for cand in candidates(c) {
            if set(dev, c.unit, c.selector, &cand).is_err() {
                continue;
            }
            let brightness = measure();
            // Always restore before deciding, so a failed measurement leaves the camera as it was.
            let _ = set(dev, c.unit, c.selector, &original);
            let trial = Trial { unit: c.unit, selector: c.selector, control: cand, brightness: brightness? };
            progress(&trial);
            if best.as_ref().is_none_or(|b| trial.brightness > b.brightness) {
                best = Some(trial.clone());
            }
            trials.push(trial);
        }
    }
    Ok(Outcome { baseline, best, trials })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(cur: &[u8], min: &[u8], max: &[u8]) -> Control {
        Control {
            unit: 4,
            selector: 6,
            guid: String::new(),
            len: cur.len() as u16,
            info: Some(3),
            cur: Some(cur.to_vec()),
            min: Some(min.to_vec()),
            max: Some(max.to_vec()),
            res: None,
            def: None,
        }
    }

    #[test]
    fn one_byte_variations_within_range() {
        let c = control(&[1, 3, 1, 0], &[0, 0, 0, 0], &[1, 3, 3, 0]);
        let cands = candidates(&c);
        assert!(cands.contains(&vec![1, 3, 2, 0]));
        assert!(cands.contains(&vec![0, 3, 1, 0]));
        assert!(cands.contains(&vec![1, 3, 3, 0]));
        assert!(!cands.contains(&vec![1, 3, 1, 0]), "current value is not a candidate");
        assert!(cands.iter().all(|v| v[3] == 0));
        assert_eq!(cands.len(), 1 + 3 + 3);
    }

    #[test]
    fn read_only_or_long_controls_are_skipped() {
        let mut c = control(&[1], &[0], &[1]);
        c.info = Some(1);
        assert!(candidates(&c).is_empty());
        let mut c = control(&[0; 40], &[0; 40], &[1; 40]);
        c.len = 40;
        assert!(candidates(&c).is_empty());
    }

    #[test]
    fn outcome_requires_clear_gain() {
        let t = |b| Trial { unit: 1, selector: 1, control: vec![], brightness: b };
        assert!(Outcome { baseline: 20.0, best: Some(t(180.0)), trials: vec![] }.found().is_some());
        assert!(Outcome { baseline: 20.0, best: Some(t(30.0)), trials: vec![] }.found().is_none());
    }
}
