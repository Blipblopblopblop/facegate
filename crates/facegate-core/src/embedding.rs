//! Face embeddings and template matching.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// A face embedding vector, L2-normalised on construction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Embedding(Vec<f32>);

impl Embedding {
    /// Build an embedding, normalising it to unit length.
    /// Returns `None` for an empty, zero or non-finite vector.
    pub fn new(mut v: Vec<f32>) -> Option<Self> {
        if v.is_empty() || v.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm <= f32::EPSILON {
            return None;
        }
        v.iter_mut().for_each(|x| *x /= norm);
        Some(Self(v))
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.0
    }

    pub fn dim(&self) -> usize {
        self.0.len()
    }

    /// Cosine similarity in `-1.0..=1.0`. Both vectors are unit length, so this is a dot product.
    pub fn similarity(&self, other: &Embedding) -> Result<f32> {
        if self.dim() != other.dim() {
            return Err(Error::DimensionMismatch { expected: self.dim(), actual: other.dim() });
        }
        Ok(self.0.iter().zip(&other.0).map(|(a, b)| a * b).sum())
    }
}

/// The best match of a probe against a set of enrolled templates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub index: usize,
    pub similarity: f32,
}

/// Find the enrolled template most similar to `probe`.
pub fn best_match(probe: &Embedding, templates: &[Embedding]) -> Result<Option<Match>> {
    let mut best: Option<Match> = None;
    for (index, t) in templates.iter().enumerate() {
        let similarity = probe.similarity(t)?;
        if best.is_none_or(|b| similarity > b.similarity) {
            best = Some(Match { index, similarity });
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(v: &[f32]) -> Embedding {
        Embedding::new(v.to_vec()).unwrap()
    }

    #[test]
    fn normalises() {
        let x = e(&[3.0, 4.0]);
        assert!((x.as_slice()[0] - 0.6).abs() < 1e-6);
        assert!((x.as_slice()[1] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn rejects_degenerate_vectors() {
        assert!(Embedding::new(vec![]).is_none());
        assert!(Embedding::new(vec![0.0, 0.0]).is_none());
        assert!(Embedding::new(vec![f32::NAN, 1.0]).is_none());
    }

    #[test]
    fn similarity_bounds() {
        let a = e(&[1.0, 0.0]);
        assert!((a.similarity(&e(&[2.0, 0.0])).unwrap() - 1.0).abs() < 1e-6);
        assert!(a.similarity(&e(&[0.0, 1.0])).unwrap().abs() < 1e-6);
        assert!((a.similarity(&e(&[-1.0, 0.0])).unwrap() + 1.0).abs() < 1e-6);
    }

    #[test]
    fn dimension_mismatch_is_an_error() {
        assert!(e(&[1.0, 0.0]).similarity(&e(&[1.0, 0.0, 0.0])).is_err());
    }

    #[test]
    fn picks_best_template() {
        let probe = e(&[1.0, 0.1]);
        let templates = [e(&[0.0, 1.0]), e(&[1.0, 0.0]), e(&[-1.0, 0.0])];
        let m = best_match(&probe, &templates).unwrap().unwrap();
        assert_eq!(m.index, 1);
        assert!(best_match(&probe, &[]).unwrap().is_none());
    }
}
