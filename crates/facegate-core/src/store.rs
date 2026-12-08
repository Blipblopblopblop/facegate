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

/// Write a user's templates atomically with mode 0600 inside a 0700 directory.
pub fn save(state_dir: &Path, user: &str, store: &UserStore) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

    let path = user_path(state_dir, user)?;
    let dir = path.parent().expect("user_path has a parent");
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io { path, source }
    };
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(io(dir))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(io(dir))?;

    let tmp = dir.join(format!(".{user}.json.tmp"));
    let json =
        serde_json::to_vec_pretty(store).map_err(|source| Error::Store { path: path.clone(), source })?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(io(&tmp))?;
    f.write_all(&json).and_then(|()| f.sync_all()).map_err(io(&tmp))?;
    std::fs::rename(&tmp, &path).map_err(io(&path))
}

/// Delete a user's templates. Returns whether a file existed.
pub fn delete(state_dir: &Path, user: &str) -> Result<bool> {
    let path = user_path(state_dir, user)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(Error::Io { path, source }),
    }
}

/// Current time as Unix seconds.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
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
    fn save_load_delete() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("facegate-store-{}", std::process::id()));
        let mut s = UserStore::new("m");
        s.faces.push(FaceTemplate { id: 1, label: "x".into(), created: now(), embeddings: vec![] });
        save(&dir, "alice", &s).unwrap();
        assert_eq!(load(&dir, "alice").unwrap(), Some(s));
        let mode = std::fs::metadata(user_path(&dir, "alice").unwrap()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(delete(&dir, "alice").unwrap());
        assert!(!delete(&dir, "alice").unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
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
