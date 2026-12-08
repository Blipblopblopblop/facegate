//! Vision pipeline interfaces.
//!
//! The pipeline is: frame, [`FaceDetector`], alignment, [`FaceEmbedder`],
//! [`LivenessCheck`], then template matching in `facegate-core`.
//!
//! Implementations backed by ONNX Runtime (the `ort` crate) arrive in
//! milestone M2. Model choice is restricted to permissively licensed
//! weights; see `docs/adr/0003-onnx-runtime-and-models.md`.

use facegate_core::embedding::Embedding;

/// A grayscale (IR) or RGB frame in row-major order.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 8-bit grayscale; what IR cameras deliver.
    Gray8,
    /// 24-bit RGB.
    Rgb24,
}

/// An axis-aligned face box with five landmarks (eyes, nose, mouth corners).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub score: f32,
    pub landmarks: [(f32, f32); 5],
}

/// Finds faces in a frame.
pub trait FaceDetector {
    fn detect(&mut self, frame: &Frame) -> Vec<Detection>;
}

/// Turns an aligned face crop into an embedding.
pub trait FaceEmbedder {
    /// Stable identifier of the model, stored with templates.
    fn model_id(&self) -> &str;
    fn embed(&mut self, frame: &Frame, face: &Detection) -> Option<Embedding>;
}

/// Liveness verdict for a sequence of frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    Live,
    Spoof,
    Inconclusive,
}

/// Presentation-attack detection (photo, screen, mask).
pub trait LivenessCheck {
    fn check(&mut self, frames: &[Frame], face: &Detection) -> Liveness;
}
