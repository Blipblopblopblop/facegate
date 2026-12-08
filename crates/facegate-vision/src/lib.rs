//! Vision pipeline: detect → align → embed.
//!
//! * [`detect::YuNet`]: face detection with five landmarks (OpenCV Zoo YuNet, MIT).
//! * [`align`]: similarity transform of the landmarks onto the 112×112 template.
//! * [`embed::SFace`]: 128-dimensional face embedding (OpenCV Zoo SFace, Apache-2.0).
//!
//! Inference runs on the CPU with `tract`, a pure-Rust ONNX runtime, so the
//! sandboxed daemon needs no native ML libraries. See ADR-0003.

pub mod align;
pub mod detect;
pub mod embed;

use std::path::{Path, PathBuf};

use facegate_core::embedding::Embedding;
use facegate_core::frame::GrayFrame;

pub use detect::Detection;

/// Errors from loading or running models.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("model {path}: {message}")]
    Model { path: PathBuf, message: String },
    #[error("inference failed: {0}")]
    Inference(String),
}

/// File names of the bundled models inside the model directory.
pub const DETECTOR_FILE: &str = "face_detection_yunet_2023mar.onnx";
pub const EMBEDDER_FILE: &str = "face_recognition_sface_2021dec.onnx";

/// Default model directory.
pub const DEFAULT_MODEL_DIR: &str = "/usr/share/facegate/models";

/// Identifier stored with templates so that embeddings from different models
/// are never compared.
pub const MODEL_ID: &str = "sface-2021dec";

/// Detector and embedder together.
#[derive(Debug)]
pub struct Pipeline {
    pub detector: detect::YuNet,
    pub embedder: embed::SFace,
}

/// The result of running the pipeline on one frame.
#[derive(Debug, Clone)]
pub struct FaceSample {
    pub detection: Detection,
    pub embedding: Embedding,
}

impl Pipeline {
    pub fn load(model_dir: &Path) -> Result<Self, Error> {
        Ok(Self {
            detector: detect::YuNet::load(&model_dir.join(DETECTOR_FILE))?,
            embedder: embed::SFace::load(&model_dir.join(EMBEDDER_FILE))?,
        })
    }

    /// Detect the most prominent face and embed it. `None` when no face is found.
    pub fn process(&self, frame: &GrayFrame) -> Result<Option<FaceSample>, Error> {
        let faces = self.detector.detect(frame)?;
        let Some(face) = faces.into_iter().max_by(|a, b| a.area().total_cmp(&b.area())) else {
            return Ok(None);
        };
        let crop = align::align(frame, &face.landmarks);
        Ok(self.embedder.embed(&crop)?.map(|embedding| FaceSample { detection: face, embedding }))
    }
}
