//! Strobe-synchronised liveness.
//!
//! Windows Hello–class IR cameras fire their emitter on alternate frames. A
//! real face in front of the laptop is lit by that emitter: it is bright in the
//! lit frame and much darker in the neighbouring unlit frame, while the distant
//! background changes little. This proves that a physical object at face
//! distance is lit *by our emitter* in sync with capture, which rejects
//! screens (no IR), replayed or injected video (no sync), and pictures of a
//! face far from the camera.
//!
//! It does **not** reject a toner-printed photo held in front of the camera;
//! that needs a trained presentation-attack-detection model (see
//! docs/SECURITY_MODEL.md).

use facegate_core::frame::GrayFrame;

use crate::Detection;

/// Measured emitter response for one lit/unlit frame pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrobeEvidence {
    /// Mean brightness gained in the face box when the emitter fires.
    pub face_response: f32,
    /// Mean brightness gained at the left and right image borders.
    pub background_response: f32,
}

/// Thresholds for [`StrobeEvidence::is_live`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrobePolicy {
    /// Minimum face brightness gain (0–255 scale).
    pub min_face_response: f32,
    /// The face must gain at least this many times the background gain (plus a margin).
    pub min_ratio: f32,
}

impl Default for StrobePolicy {
    fn default() -> Self {
        // Measured on a Dell Latitude 3440 at ~45 cm: face +120…140, background +17…19.
        Self { min_face_response: 25.0, min_ratio: 2.0 }
    }
}

impl StrobeEvidence {
    pub fn is_live(&self, policy: &StrobePolicy) -> bool {
        self.face_response >= policy.min_face_response
            && self.face_response >= policy.min_ratio * self.background_response.max(0.0) + 10.0
    }
}

fn region_mean(f: &GrayFrame, x0: f32, y0: f32, w: f32, h: f32) -> f32 {
    let xs = x0.max(0.0) as usize..((x0 + w).max(0.0) as usize).min(f.width);
    let ys = y0.max(0.0) as usize..((y0 + h).max(0.0) as usize).min(f.height);
    let (mut sum, mut n) = (0u64, 0u64);
    for y in ys {
        for x in xs.clone() {
            sum += u64::from(f.data[y * f.width + x]);
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum as f32 / n as f32 }
}

/// Compare the face in a lit frame with the same region in the adjacent unlit frame.
/// Returns `None` if the frames differ in size.
pub fn strobe_evidence(lit: &GrayFrame, unlit: &GrayFrame, face: &Detection) -> Option<StrobeEvidence> {
    if lit.width != unlit.width || lit.height != unlit.height {
        return None;
    }
    // Inner 60% of the box: skin only, no hair or background.
    let (w, h) = (face.width * 0.6, face.height * 0.6);
    let (x, y) = (face.x + face.width * 0.2, face.y + face.height * 0.2);
    let face_response = region_mean(lit, x, y, w, h) - region_mean(unlit, x, y, w, h);
    let bw = lit.width as f32 * 0.12;
    let fh = lit.height as f32;
    let border = |f: &GrayFrame| {
        (region_mean(f, 0.0, 0.0, bw, fh) + region_mean(f, f.width as f32 - bw, 0.0, bw, fh)) / 2.0
    };
    Some(StrobeEvidence { face_response, background_response: border(lit) - border(unlit) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(bg: u8, face: u8) -> GrayFrame {
        let (w, h) = (100, 60);
        let mut data = vec![bg; w * h];
        for y in 20..40 {
            for x in 40..60 {
                data[y * w + x] = face;
            }
        }
        GrayFrame::new(w, h, data).unwrap()
    }

    fn face() -> Detection {
        Detection { x: 40.0, y: 20.0, width: 20.0, height: 20.0, score: 0.9, landmarks: [(0.0, 0.0); 5] }
    }

    #[test]
    fn lit_face_is_live() {
        let e = strobe_evidence(&frame(20, 160), &frame(3, 3), &face()).unwrap();
        assert!((e.face_response - 157.0).abs() < 1e-3);
        assert!((e.background_response - 17.0).abs() < 1e-3);
        assert!(e.is_live(&StrobePolicy::default()));
    }

    #[test]
    fn unlit_or_uniformly_lit_is_not_live() {
        // Emitter makes no difference (e.g. screen, injected video).
        let e = strobe_evidence(&frame(20, 160), &frame(20, 160), &face()).unwrap();
        assert!(!e.is_live(&StrobePolicy::default()));
        // Everything brightens equally (picture far away / not near the emitter).
        let e = strobe_evidence(&frame(90, 90), &frame(30, 30), &face()).unwrap();
        assert!(!e.is_live(&StrobePolicy::default()));
    }

    #[test]
    fn size_mismatch() {
        let small = GrayFrame::new(10, 10, vec![0; 100]).unwrap();
        assert!(strobe_evidence(&frame(1, 1), &small, &face()).is_none());
    }
}
