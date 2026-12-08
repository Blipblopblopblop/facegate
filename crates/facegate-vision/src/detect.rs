//! YuNet face detector.
//!
//! Input: a 1×3×640×640 BGR tensor with raw 0-255 values; the frame is placed
//! in the top-left corner and the rest is zero padding. Output: per stride
//! (8, 16, 32) a class score, an objectness score, a box and five landmarks
//! per anchor-free grid cell. Decoding follows OpenCV's `FaceDetectorYN`.

use std::path::Path;

use facegate_core::frame::GrayFrame;
use tract_onnx::prelude::*;

use crate::Error;

/// Side of the square network input. 320 is ~4× faster than 640; accuracy is
/// recovered by the two-stage search in [`crate::Pipeline::locate`].
pub const DEFAULT_INPUT: usize = 320;
const STRIDES: [usize; 3] = [8, 16, 32];

/// A detected face in frame coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub score: f32,
    /// Right eye, left eye, nose tip, right and left mouth corner (subject's view).
    pub landmarks: [(f32, f32); 5],
}

impl Detection {
    pub fn area(&self) -> f32 {
        self.width * self.height
    }

    fn iou(&self, o: &Detection) -> f32 {
        let x1 = self.x.max(o.x);
        let y1 = self.y.max(o.y);
        let x2 = (self.x + self.width).min(o.x + o.width);
        let y2 = (self.y + self.height).min(o.y + o.height);
        let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
        let union = self.area() + o.area() - inter;
        if union <= 0.0 { 0.0 } else { inter / union }
    }
}

type Plan = TypedRunnableModel<TypedModel>;

pub struct YuNet {
    plan: Plan,
    input: usize,
    pub score_threshold: f32,
    pub nms_threshold: f32,
}

impl std::fmt::Debug for YuNet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YuNet").field("score_threshold", &self.score_threshold).finish_non_exhaustive()
    }
}

pub(crate) fn model_err(path: &Path, e: impl std::fmt::Display) -> Error {
    Error::Model { path: path.to_path_buf(), message: e.to_string() }
}

impl YuNet {
    pub fn load(path: &Path) -> Result<Self, Error> {
        Self::load_with_size(path, DEFAULT_INPUT)
    }

    /// Load with a custom square input size (a multiple of 32).
    pub fn load_with_size(path: &Path, input: usize) -> Result<Self, Error> {
        if input == 0 || !input.is_multiple_of(32) {
            return Err(model_err(path, "input size must be a positive multiple of 32"));
        }
        let plan = tract_onnx::onnx()
            .model_for_path(path)
            .map(forget_shapes)
            .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, input, input]).into()))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(|e| model_err(path, e))?;
        Ok(Self { plan, input, score_threshold: 0.7, nms_threshold: 0.3 })
    }

    /// Detect faces. Frames larger than the network input are downscaled first.
    pub fn detect(&self, frame: &GrayFrame) -> Result<Vec<Detection>, Error> {
        let input_size = self.input;
        let scale =
            (input_size as f32 / frame.width as f32).min(input_size as f32 / frame.height as f32).min(1.0);
        let (w, h) = ((frame.width as f32 * scale) as usize, (frame.height as f32 * scale) as usize);

        let mut input = vec![0f32; 3 * input_size * input_size];
        for y in 0..h {
            for x in 0..w {
                let v = if scale == 1.0 {
                    f32::from(frame.data[y * frame.width + x])
                } else {
                    frame.sample(x as f32 / scale, y as f32 / scale)
                };
                for c in 0..3 {
                    input[c * input_size * input_size + y * input_size + x] = v;
                }
            }
        }
        let tensor = Tensor::from_shape(&[1, 3, input_size, input_size], &input)
            .map_err(|e| Error::Inference(e.to_string()))?;
        let outputs = self.plan.run(tvec!(tensor.into())).map_err(|e| Error::Inference(e.to_string()))?;
        if outputs.len() != 12 {
            return Err(Error::Inference(format!("expected 12 outputs, got {}", outputs.len())));
        }
        let view = |i: usize| -> Result<&[f32], Error> {
            outputs[i].as_slice::<f32>().map_err(|e| Error::Inference(e.to_string()))
        };

        let mut faces = Vec::new();
        for (si, &stride) in STRIDES.iter().enumerate() {
            let (cls, obj, bbox, kps) = (view(si)?, view(si + 3)?, view(si + 6)?, view(si + 9)?);
            let cols = input_size / stride;
            let cells = cols * cols;
            if cls.len() < cells || obj.len() < cells || bbox.len() < cells * 4 || kps.len() < cells * 10 {
                return Err(Error::Inference(format!("unexpected output size at stride {stride}")));
            }
            for idx in 0..cells {
                let score = (cls[idx].clamp(0.0, 1.0) * obj[idx].clamp(0.0, 1.0)).sqrt();
                if score < self.score_threshold {
                    continue;
                }
                let (r, c) = ((idx / cols) as f32, (idx % cols) as f32);
                let s = stride as f32;
                let cx = (c + bbox[idx * 4]) * s;
                let cy = (r + bbox[idx * 4 + 1]) * s;
                let bw = bbox[idx * 4 + 2].exp() * s;
                let bh = bbox[idx * 4 + 3].exp() * s;
                let mut landmarks = [(0.0, 0.0); 5];
                for (n, l) in landmarks.iter_mut().enumerate() {
                    *l = (
                        (kps[idx * 10 + 2 * n] + c) * s / scale,
                        (kps[idx * 10 + 2 * n + 1] + r) * s / scale,
                    );
                }
                faces.push(Detection {
                    x: (cx - bw / 2.0) / scale,
                    y: (cy - bh / 2.0) / scale,
                    width: bw / scale,
                    height: bh / scale,
                    score,
                    landmarks,
                });
            }
        }
        Ok(nms(faces, self.nms_threshold))
    }
}

/// Drop every intermediate shape the file declares. YuNet's ONNX file carries
/// 640×640 shape annotations; the network itself is fully convolutional, so
/// without them tract can re-derive shapes for other input sizes.
fn forget_shapes(mut model: InferenceModel) -> InferenceModel {
    let outlets: Vec<OutletId> = model
        .nodes()
        .iter()
        .flat_map(|n| (0..n.outputs.len()).map(move |i| OutletId::new(n.id, i)))
        .collect();
    for o in outlets {
        if let Ok(fact) = model.outlet_fact(o) {
            let dt = fact.datum_type;
            let _ = model.set_outlet_fact(o, InferenceFact { datum_type: dt, ..InferenceFact::default() });
        }
    }
    model
}

/// Greedy non-maximum suppression.
pub fn nms(mut faces: Vec<Detection>, threshold: f32) -> Vec<Detection> {
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Detection> = Vec::new();
    for f in faces {
        if kept.iter().all(|k| k.iou(&f) <= threshold) {
            kept.push(f);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(x: f32, score: f32) -> Detection {
        Detection { x, y: 0.0, width: 10.0, height: 10.0, score, landmarks: [(0.0, 0.0); 5] }
    }

    #[test]
    fn nms_keeps_best_of_overlapping() {
        let kept = nms(vec![det(0.0, 0.8), det(1.0, 0.9), det(50.0, 0.75)], 0.3);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].score, 0.9);
        assert_eq!(kept[1].x, 50.0);
    }
}
