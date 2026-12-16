//! SFace face embedder: aligned 112×112 crop → 128-d unit vector.
//!
//! Input is a 1×3×112×112 RGB tensor with raw 0-255 values (OpenCV feeds it
//! with `blobFromImage(img, 1.0, …, swapRB = true)`). Grayscale IR crops are
//! replicated into all three channels.

use std::path::Path;

use facegate_core::embedding::Embedding;
use facegate_core::frame::GrayFrame;
use tract_onnx::prelude::*;

use crate::Error;
use crate::align::SIZE;
use crate::detect::model_err;

pub struct SFace {
    plan: TypedRunnableModel<TypedModel>,
}

impl std::fmt::Debug for SFace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SFace").finish_non_exhaustive()
    }
}

impl SFace {
    pub fn load(path: &Path) -> Result<Self, Error> {
        let plan = tract_onnx::onnx()
            .model_for_path(path)
            .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, SIZE, SIZE]).into()))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(|e| model_err(path, e))?;
        Ok(Self { plan })
    }

    /// Embed an aligned crop. `None` if the model returns a degenerate vector.
    pub fn embed(&self, crop: &GrayFrame) -> Result<Option<Embedding>, Error> {
        if crop.width != SIZE || crop.height != SIZE {
            return Err(Error::Inference(format!("crop must be {SIZE}x{SIZE}")));
        }
        let plane: Vec<f32> = crop.data.iter().map(|&b| f32::from(b)).collect();
        let input = [plane.as_slice(), plane.as_slice(), plane.as_slice()].concat();
        let tensor =
            Tensor::from_shape(&[1, 3, SIZE, SIZE], &input).map_err(|e| Error::Inference(e.to_string()))?;
        let out = self.plan.run(tvec!(tensor.into())).map_err(|e| Error::Inference(e.to_string()))?;
        let v = out[0].as_slice::<f32>().map_err(|e| Error::Inference(e.to_string()))?;
        Ok(Embedding::new(v.to_vec()))
    }
}
