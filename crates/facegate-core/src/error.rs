use std::path::PathBuf;

/// Errors produced by `facegate-core`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid configuration in {path}: {source}")]
    Config {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("configuration value out of range: {0}")]
    Invalid(String),

    #[error("malformed template store {path}: {source}")]
    Store {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("sealed template store {path}: {reason}")]
    Sealed { path: PathBuf, reason: String },

    #[error("invalid user name {0:?}")]
    InvalidUser(String),

    #[error("embedding dimension mismatch: expected {expected}, got {actual}")]
    DimensionMismatch { expected: usize, actual: usize },

    #[error("IPC error: {0}")]
    Ipc(String),
}

/// Convenience alias.
pub type Result<T, E = Error> = std::result::Result<T, E>;
