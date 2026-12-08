//! Per-user template store: `<state_dir>/models/<user>.json`.
//!
//! Templates are biometric data. Files are created `0600 root:root` by the daemon;
//! encryption at rest (TPM2 / systemd-creds) is planned for milestone M4.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::embedding::Embedding;
use crate::{Error, Result};

/// Current on-disk format version.
pub const STORE_VERSION: u32 = 1;

/// One enrolled face (a user may enrol several, e.g. with and without glasses).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceTemplate {
    pub id: u32,
    pub label: String,
    /// Unix seconds.
    pub created: u64,
    pub embeddings: Vec<Embedding>,
}

/// All templates of one user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserStore {
    pub version: u32,
    /// Identifier of the embedding model that produced the templates.
    /// Templates from a different model are never compared.
    pub model_id: String,
    pub faces: Vec<FaceTemplate>,
}

impl UserStore {
    pub fn new(model_id: impl Into<String>) -> Self {
        Self { version: STORE_VERSION, model_id: model_id.into(), faces: Vec::new() }
    }

    /// All embeddings of all faces, flattened.
    pub fn embeddings(&self) -> impl Iterator<Item = &Embedding> {
        self.faces.iter().flat_map(|f| f.embeddings.iter())
    }
}

/// Reject anything that is not a plausible POSIX login name, so a user name
/// can never be used for path traversal.
pub fn validate_user(user: &str) -> Result<()> {
    let ok = !user.is_empty()
        && user.len() <= 64
        && !user.starts_with('-')
        && !user.starts_with('.')
        && user.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'$'));
    if ok { Ok(()) } else { Err(Error::InvalidUser(user.to_owned())) }
}

/// Path of a user's template file.
pub fn user_path(state_dir: &Path, user: &str) -> Result<PathBuf> {
    validate_user(user)?;
    Ok(state_dir.join("models").join(format!("{user}.json")))
}

/// Load a user's templates. `Ok(None)` when the user has not enrolled.
pub fn load(state_dir: &Path, user: &str) -> Result<Option<UserStore>> {
    let path = user_path(state_dir, user)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::Io { path, source }),
    };
    let store = serde_json::from_str(&text).map_err(|source| Error::Store { path, source })?;
    Ok(Some(store))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_names() {
        for good in ["ali", "a.b", "user_1", "svc-x", "machine$"] {
            validate_user(good).unwrap();
        }
        for bad in ["", "../etc/passwd", "a/b", "-rf", ".hidden", "a b", &"x".repeat(65)] {
            assert!(validate_user(bad).is_err(), "{bad:?} accepted");
        }
    }

    #[test]
    fn missing_user_is_not_enrolled() {
        let dir = std::env::temp_dir().join(format!("facegate-test-{}", std::process::id()));
        assert!(load(&dir, "nobody").unwrap().is_none());
    }

    #[test]
    fn roundtrip() {
        let mut s = UserStore::new("test-model");
        s.faces.push(FaceTemplate {
            id: 1,
            label: "default".into(),
            created: 0,
            embeddings: vec![Embedding::new(vec![1.0, 2.0]).unwrap()],
        });
        let json = serde_json::to_string(&s).unwrap();
        let back: UserStore = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.embeddings().count(), 1);
    }
}
