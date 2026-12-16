//! Camera frames shared by the camera and vision crates.

/// An 8-bit grayscale frame in row-major order. IR cameras deliver this
/// natively; RGB/YUYV cameras are reduced to their luma channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayFrame {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl GrayFrame {
    /// Build a frame, checking that `data` holds exactly `width * height` bytes.
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Option<Self> {
        (width > 0 && height > 0 && data.len() == width * height).then_some(Self { width, height, data })
    }

    /// Pixel value, or 0 outside the frame.
    pub fn get(&self, x: isize, y: isize) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            0
        } else {
            self.data[y as usize * self.width + x as usize]
        }
    }

    /// Bilinear sample at a sub-pixel position.
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let p = |dx, dy| f32::from(self.get(x0 + dx, y0 + dy));
        let top = p(0, 0) * (1.0 - fx) + p(1, 0) * fx;
        let bottom = p(0, 1) * (1.0 - fx) + p(1, 1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// Copy a rectangle; parts outside the frame are filled with 0.
    pub fn crop(&self, x: isize, y: isize, width: usize, height: usize) -> GrayFrame {
        let mut data = Vec::with_capacity(width * height);
        for yy in 0..height as isize {
            for xx in 0..width as isize {
                data.push(self.get(x + xx, y + yy));
            }
        }
        GrayFrame { width, height, data }
    }

    /// Mean brightness (0-255).
    pub fn mean(&self) -> f32 {
        self.data.iter().map(|&b| u64::from(b)).sum::<u64>() as f32 / self.data.len() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_and_sampling() {
        assert!(GrayFrame::new(2, 2, vec![0; 3]).is_none());
        let f = GrayFrame::new(2, 2, vec![0, 100, 100, 200]).unwrap();
        assert_eq!(f.get(1, 1), 200);
        assert_eq!(f.get(-1, 0), 0);
        assert!((f.sample(0.5, 0.5) - 100.0).abs() < 1e-4);
        assert!((f.mean() - 100.0).abs() < 1e-4);
        let c = f.crop(1, 0, 2, 2);
        assert_eq!(c.data, vec![100, 0, 200, 0]);
    }
}
