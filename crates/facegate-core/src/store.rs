//! Per-user template store: `<state_dir>/models/<user>.json`.
//!
//! Templates are biometric data. Files are created `0600 root:root` by the daemon.
//! With a [`SealKey`] they are also encrypted (XChaCha20-Poly1305, bound to
//! the user name). The daemon gets the key as a systemd credential that
//! systemd decrypts at service start, normally with the TPM, so a copied disk
//! does not reveal the templates. Files written without a key stay readable
//! JSON, and [`migrate`] seals them once a key exists.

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

/// Name of the systemd credential holding the template key.
pub const KEY_CREDENTIAL: &str = "facegate.template-key";

/// A 256-bit key sealing the template files.
pub struct SealKey([u8; 32]);

impl std::fmt::Debug for SealKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SealKey(…)")
    }
}

impl SealKey {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        <[u8; 32]>::try_from(bytes).ok().map(Self)
    }

    /// The key systemd passed to this service (`ImportCredential=`), if any.
    pub fn from_credentials() -> Option<std::io::Result<Self>> {
        let dir = std::env::var_os("CREDENTIALS_DIRECTORY")?;
        let path = Path::new(&dir).join(KEY_CREDENTIAL);
        match std::fs::read(&path) {
            Ok(bytes) => Some(Self::from_bytes(&bytes).ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "template key must be 32 bytes")
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => Some(Err(e)),
        }
    }

    fn cipher(&self) -> chacha20poly1305::XChaCha20Poly1305 {
        use chacha20poly1305::KeyInit as _;
        chacha20poly1305::XChaCha20Poly1305::new(&self.0.into())
    }
}

/// On-disk form of an encrypted store.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    sealed: u32,
    nonce: String,
    ciphertext: String,
}

/// What a sealed file holds; part of the associated data, so a file of one
/// kind never opens as another.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Templates,
    WalletSecret,
}

/// Associated data: a file only opens as the kind and user it was written for.
fn aad(kind: Kind, user: &str) -> Vec<u8> {
    let label = match kind {
        Kind::Templates => "facegate-templates-v1",
        Kind::WalletSecret => "facegate-wallet-v1",
    };
    format!("{label}:{user}").into_bytes()
}

fn seal(key: &SealKey, kind: Kind, user: &str, plain: &[u8]) -> std::result::Result<Vec<u8>, String> {
    use base64::Engine as _;
    use chacha20poly1305::aead::{Aead as _, Payload};
    let mut nonce = [0u8; 24];
    getrandom::fill(&mut nonce).map_err(|e| format!("random nonce: {e}"))?;
    let ct = key
        .cipher()
        .encrypt(&nonce.into(), Payload { msg: plain, aad: &aad(kind, user) })
        .map_err(|_| "encryption failed".to_owned())?;
    let b64 = base64::engine::general_purpose::STANDARD;
    let sealed = Sealed { sealed: 1, nonce: b64.encode(nonce), ciphertext: b64.encode(ct) };
    serde_json::to_vec(&sealed).map_err(|e| e.to_string())
}

fn open(key: &SealKey, kind: Kind, user: &str, sealed: &Sealed) -> std::result::Result<Vec<u8>, String> {
    use base64::Engine as _;
    use chacha20poly1305::aead::{Aead as _, Payload};
    if sealed.sealed != 1 {
        return Err(format!("unknown sealed format {}", sealed.sealed));
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let nonce = b64.decode(&sealed.nonce).map_err(|e| e.to_string())?;
    let nonce = <[u8; 24]>::try_from(nonce.as_slice()).map_err(|_| "bad nonce".to_owned())?;
    let ct = b64.decode(&sealed.ciphertext).map_err(|e| e.to_string())?;
    key.cipher()
        .decrypt(&nonce.into(), Payload { msg: &ct, aad: &aad(kind, user) })
        .map_err(|_| "cannot decrypt: wrong key or damaged file (re-enrol)".to_owned())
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
/// Reads sealed files with `key`, and plain ones with or without it.
pub fn load(state_dir: &Path, user: &str, key: Option<&SealKey>) -> Result<Option<UserStore>> {
    Ok(load_inner(state_dir, user, key)?.map(|(store, _)| store))
}

/// The store and whether its file is sealed.
fn load_inner(state_dir: &Path, user: &str, key: Option<&SealKey>) -> Result<Option<(UserStore, bool)>> {
    let path = user_path(state_dir, user)?;
    let bytes = match std::fs::read(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::Io { path, source }),
    };
    let (plain, sealed) = match serde_json::from_slice::<Sealed>(&bytes) {
        Ok(s) => {
            let key = key.ok_or_else(|| Error::Sealed {
                path: path.clone(),
                reason: "encrypted, but the template key is not available".into(),
            })?;
            (
                open(key, Kind::Templates, user, &s)
                    .map_err(|reason| Error::Sealed { path: path.clone(), reason })?,
                true,
            )
        }
        Err(_) => (bytes, false),
    };
    let store = serde_json::from_slice(&plain).map_err(|source| Error::Store { path, source })?;
    Ok(Some((store, sealed)))
}

/// Write a user's templates atomically with mode 0600 inside a 0700 directory,
/// sealed when `key` is given.
pub fn save(state_dir: &Path, user: &str, store: &UserStore, key: Option<&SealKey>) -> Result<()> {
    let path = user_path(state_dir, user)?;
    let dir = path.parent().expect("user_path has a parent");
    let mut json =
        serde_json::to_vec_pretty(store).map_err(|source| Error::Store { path: path.clone(), source })?;
    if let Some(key) = key {
        json = seal(key, Kind::Templates, user, &json)
            .map_err(|reason| Error::Sealed { path: path.clone(), reason })?;
    }
    write_private(dir, &path, &format!(".{user}.json.tmp"), &json)
}

/// Create `dir` (0700) and atomically write `path` (0600) through a temporary file.
fn write_private(dir: &Path, path: &Path, tmp_name: &str, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io { path, source }
    };
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(io(dir))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(io(dir))?;
    let tmp = dir.join(tmp_name);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(io(&tmp))?;
    f.write_all(bytes).and_then(|()| f.sync_all()).map_err(io(&tmp))?;
    std::fs::rename(&tmp, path).map_err(io(path))
}

/// Path of a user's sealed wallet secret.
fn wallet_path(state_dir: &Path, user: &str) -> Result<PathBuf> {
    validate_user(user)?;
    Ok(state_dir.join("wallets").join(format!("{user}.sealed")))
}

/// A user's KWallet secret: random, created on first use, stored sealed.
/// It replaces the login password as the wallet's password, so the wallet
/// opens at login whether the face or the password was used (Touch ID style).
/// Needs a [`SealKey`]: the secret is never stored in the clear.
pub fn wallet_secret(state_dir: &Path, user: &str, key: &SealKey) -> Result<String> {
    use base64::Engine as _;
    let path = wallet_path(state_dir, user)?;
    match std::fs::read(&path) {
        Ok(bytes) => {
            let sealed: Sealed = serde_json::from_slice(&bytes)
                .map_err(|source| Error::Store { path: path.clone(), source })?;
            let plain = open(key, Kind::WalletSecret, user, &sealed)
                .map_err(|reason| Error::Sealed { path: path.clone(), reason })?;
            String::from_utf8(plain)
                .map_err(|_| Error::Sealed { path, reason: "wallet secret is not text".into() })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut raw = [0u8; 32];
            getrandom::fill(&mut raw)
                .map_err(|e| Error::Sealed { path: path.clone(), reason: format!("random secret: {e}") })?;
            let secret = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
            let sealed = seal(key, Kind::WalletSecret, user, secret.as_bytes())
                .map_err(|reason| Error::Sealed { path: path.clone(), reason })?;
            let dir = path.parent().expect("wallet_path has a parent");
            write_private(dir, &path, &format!(".{user}.sealed.tmp"), &sealed)?;
            Ok(secret)
        }
        Err(source) => Err(Error::Io { path, source }),
    }
}

/// Seal every plain store under `state_dir`. Returns how many were sealed.
pub fn migrate(state_dir: &Path, key: &SealKey) -> Result<usize> {
    let dir = state_dir.join("models");
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(source) => return Err(Error::Io { path: dir, source }),
    };
    let mut sealed = 0;
    for path in entries.flatten().map(|e| e.path()) {
        let Some(user) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        if validate_user(user).is_err() {
            continue;
        }
        if let Some((store, false)) = load_inner(state_dir, user, Some(key))? {
            save(state_dir, user, &store, Some(key))?;
            sealed += 1;
        }
    }
    Ok(sealed)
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
        assert!(load(&dir, "nobody", None).unwrap().is_none());
    }

    #[test]
    fn save_load_delete() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("facegate-store-{}", std::process::id()));
        let mut s = UserStore::new("m");
        s.faces.push(FaceTemplate { id: 1, label: "x".into(), created: now(), embeddings: vec![] });
        save(&dir, "alice", &s, None).unwrap();
        assert_eq!(load(&dir, "alice", None).unwrap(), Some(s));
        let mode = std::fs::metadata(user_path(&dir, "alice").unwrap()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(delete(&dir, "alice").unwrap());
        assert!(!delete(&dir, "alice").unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sealed_stores_need_the_key_and_the_right_user() {
        let dir = std::env::temp_dir().join(format!("facegate-sealed-{}", std::process::id()));
        let key = SealKey::from_bytes(&[7; 32]).unwrap();
        let other = SealKey::from_bytes(&[8; 32]).unwrap();
        let mut s = UserStore::new("m");
        s.faces.push(FaceTemplate {
            id: 1,
            label: "x".into(),
            created: 1,
            embeddings: vec![Embedding::new(vec![0.25, -1.0]).unwrap()],
        });

        // Plain file, then migrated: sealed on disk, same content through the key.
        save(&dir, "alice", &s, None).unwrap();
        assert_eq!(migrate(&dir, &key).unwrap(), 1);
        assert_eq!(migrate(&dir, &key).unwrap(), 0, "already sealed");
        let raw = std::fs::read_to_string(user_path(&dir, "alice").unwrap()).unwrap();
        assert!(raw.contains("\"sealed\":1") && !raw.contains("embeddings"));
        assert_eq!(load(&dir, "alice", Some(&key)).unwrap(), Some(s.clone()));

        // Without the key, with another key, or moved to another user: refused.
        assert!(matches!(load(&dir, "alice", None), Err(Error::Sealed { .. })));
        assert!(matches!(load(&dir, "alice", Some(&other)), Err(Error::Sealed { .. })));
        std::fs::copy(user_path(&dir, "alice").unwrap(), user_path(&dir, "bob").unwrap()).unwrap();
        assert!(matches!(load(&dir, "bob", Some(&key)), Err(Error::Sealed { .. })));

        assert!(SealKey::from_bytes(&[0; 16]).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wallet_secret_is_stable_sealed_and_per_user() {
        let dir = std::env::temp_dir().join(format!("facegate-wallet-{}", std::process::id()));
        let key = SealKey::from_bytes(&[9; 32]).unwrap();
        let a = wallet_secret(&dir, "alice", &key).unwrap();
        assert_eq!(a.len(), 43);
        assert_eq!(wallet_secret(&dir, "alice", &key).unwrap(), a, "created once");
        assert_ne!(wallet_secret(&dir, "bob", &key).unwrap(), a);
        let raw = std::fs::read_to_string(wallet_path(&dir, "alice").unwrap()).unwrap();
        assert!(!raw.contains(&a));
        // A wallet file never opens as a template store, nor for another user.
        std::fs::copy(wallet_path(&dir, "alice").unwrap(), wallet_path(&dir, "bob").unwrap()).unwrap();
        assert!(wallet_secret(&dir, "bob", &key).is_err());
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
