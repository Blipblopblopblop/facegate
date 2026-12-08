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
pub mod liveness;

use std::path::{Path, PathBuf};

use facegate_core::embedding::Embedding;
use facegate_core::frame::GrayFrame;

pub use detect::Detection;

fn largest(faces: Vec<Detection>) -> Option<Detection> {
    faces.into_iter().max_by(|a, b| a.area().total_cmp(&b.area()))
}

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

    /// Find the most prominent face with precise landmarks.
    ///
    /// Two stages: a fast low-resolution pass finds the face, then a second
    /// pass on a crop around it (where the face fills most of the network
    /// input) gives accurate landmarks for alignment. Pass `hint` (the face
    /// from the previous frame) to skip the first stage.
    pub fn locate(&self, frame: &GrayFrame, hint: Option<&Detection>) -> Result<Option<Detection>, Error> {
        let coarse = match hint {
            Some(h) => *h,
            None => match largest(self.detector.detect(frame)?) {
                Some(f) => f,
                None => return Ok(None),
            },
        };
        let side = (coarse.width.max(coarse.height) * 2.0).max(64.0);
        let x0 = (coarse.x + coarse.width / 2.0 - side / 2.0).round();
        let y0 = (coarse.y + coarse.height / 2.0 - side / 2.0).round();
        let crop = frame.crop(x0 as isize, y0 as isize, side as usize, side as usize);
        let Some(mut fine) = largest(self.detector.detect(&crop)?) else {
            return Ok(None);
        };
        fine.x += x0;
        fine.y += y0;
        for l in &mut fine.landmarks {
            l.0 += x0;
            l.1 += y0;
        }
        Ok(Some(fine))
    }

    /// Embed the face at `face` (from [`Pipeline::locate`]).
    pub fn embed(&self, frame: &GrayFrame, face: Detection) -> Result<Option<FaceSample>, Error> {
        let crop = align::align(frame, &face.landmarks);
        Ok(self.embedder.embed(&crop)?.map(|embedding| FaceSample { detection: face, embedding }))
    }

    /// Detect the most prominent face and embed it. `None` when no face is found.
    pub fn process(&self, frame: &GrayFrame) -> Result<Option<FaceSample>, Error> {
        match self.locate(frame, None)? {
            Some(face) => self.embed(frame, face),
            None => Ok(None),
        }
    }
}
