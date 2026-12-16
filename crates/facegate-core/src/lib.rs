//! Core building blocks shared by every Facegate component.
//!
//! * [`config`]: the system configuration file (`/etc/facegate/facegate.toml`).
//! * [`embedding`]: face embeddings and template matching.
//! * [`store`]: per-user enrolled face templates on disk.
//! * [`ipc`]: the protocol between the PAM module / CLI and the `facegated` daemon.

pub mod config;
pub mod embedding;
pub mod error;
pub mod frame;
pub mod ipc;
pub mod kwallet;
pub mod store;

pub use error::{Error, Result};

/// Default location of the system configuration file.
pub const DEFAULT_CONFIG_PATH: &str = "/etc/facegate/facegate.toml";

/// Default directory holding enrolled face templates (one file per user).
pub const DEFAULT_STATE_DIR: &str = "/var/lib/facegate";
