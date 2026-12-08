//! Face alignment: map five landmarks onto the standard 112×112 template with a
//! least-squares similarity transform (rotation, uniform scale, translation).

use facegate_core::frame::GrayFrame;

/// Output crop size.
pub const SIZE: usize = 112;

/// Reference landmark positions in the 112×112 crop (ArcFace / SFace template).
pub const TEMPLATE: [(f32, f32); 5] =
    [(38.2946, 51.6963), (73.5318, 51.5014), (56.0252, 71.7366), (41.5493, 92.3655), (70.7299, 92.2041)];

/// `x' = a·x − b·y + tx`, `y' = b·x + a·y + ty`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Similarity {
    pub a: f32,
    pub b: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Similarity {
    /// Least-squares fit mapping `src` onto `dst`. `None` if `src` is degenerate.
    pub fn fit(src: &[(f32, f32); 5], dst: &[(f32, f32); 5]) -> Option<Self> {
        let n = src.len() as f32;
        let mean = |p: &[(f32, f32); 5]| {
            let (sx, sy) = p.iter().fold((0.0, 0.0), |(ax, ay), &(x, y)| (ax + x, ay + y));
            (sx / n, sy / n)
        };
        let (msx, msy) = mean(src);
        let (mdx, mdy) = mean(dst);
        let (mut num_a, mut num_b, mut den) = (0.0, 0.0, 0.0);
        for (&(sx, sy), &(dx, dy)) in src.iter().zip(dst) {
            let (px, py, qx, qy) = (sx - msx, sy - msy, dx - mdx, dy - mdy);
            num_a += px * qx + py * qy;
            num_b += px * qy - py * qx;
            den += px * px + py * py;
        }
        if den <= f32::EPSILON {
            return None;
        }
        let (a, b) = (num_a / den, num_b / den);
        Some(Self { a, b, tx: mdx - (a * msx - b * msy), ty: mdy - (b * msx + a * msy) })
    }

    pub fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (self.a * x - self.b * y + self.tx, self.b * x + self.a * y + self.ty)
    }

    /// Inverse mapping (destination → source).
    pub fn invert(&self, (u, v): (f32, f32)) -> (f32, f32) {
        let det = self.a * self.a + self.b * self.b;
        let (du, dv) = (u - self.tx, v - self.ty);
        ((self.a * du + self.b * dv) / det, (-self.b * du + self.a * dv) / det)
    }
}

/// Warp the face into a 112×112 aligned crop. Falls back to an identity-scaled
/// crop only if the landmarks are degenerate (all identical).
pub fn align(frame: &GrayFrame, landmarks: &[(f32, f32); 5]) -> GrayFrame {
    let t = Similarity::fit(landmarks, &TEMPLATE).unwrap_or(Similarity { a: 1.0, b: 0.0, tx: 0.0, ty: 0.0 });
    let mut data = Vec::with_capacity(SIZE * SIZE);
    for v in 0..SIZE {
        for u in 0..SIZE {
            let (x, y) = t.invert((u as f32, v as f32));
            data.push(frame.sample(x, y).round().clamp(0.0, 255.0) as u8);
        }
    }
    GrayFrame { width: SIZE, height: SIZE, data }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_known_transform() {
        let truth = Similarity { a: 0.8, b: 0.3, tx: 5.0, ty: -7.0 };
        let src = [(10.0, 20.0), (60.0, 22.0), (35.0, 45.0), (15.0, 70.0), (55.0, 72.0)];
        let dst = src.map(|p| truth.apply(p));
        let fit = Similarity::fit(&src, &dst).unwrap();
        assert!((fit.a - truth.a).abs() < 1e-4 && (fit.b - truth.b).abs() < 1e-4);
        assert!((fit.tx - truth.tx).abs() < 1e-3 && (fit.ty - truth.ty).abs() < 1e-3);
        let back = fit.invert(fit.apply((3.0, 4.0)));
        assert!((back.0 - 3.0).abs() < 1e-3 && (back.1 - 4.0).abs() < 1e-3);
    }

    #[test]
    fn degenerate_landmarks() {
        assert!(Similarity::fit(&[(1.0, 1.0); 5], &TEMPLATE).is_none());
    }

    #[test]
    fn template_maps_to_itself() {
        let frame = GrayFrame::new(SIZE, SIZE, (0..SIZE * SIZE).map(|i| (i % 251) as u8).collect()).unwrap();
        let out = align(&frame, &TEMPLATE);
        assert_eq!(out.data[50 * SIZE + 50], frame.data[50 * SIZE + 50]);
    }
}
