//! Typed error definitions for `halcyon-config`.

use std::path::PathBuf;
use thiserror::Error;

/// Errors returned while loading, watching, or persisting Halcyon configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Failed to resolve an operating-system or portable configuration path.
    #[error("failed to resolve configuration directory: {0}")]
    PathResolution(String),

    /// I/O error reading or writing a configuration or quarantine file.
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Failed to deserialize TOML configuration.
    #[error("failed to parse TOML configuration at {path}: {source}")]
    TomlParse {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },

    /// Failed to serialize configuration to TOML.
    #[error("failed to serialize TOML configuration: {0}")]
    TomlSerialize(#[from] toml::ser::Error),

    /// Failed to parse a motion preset JSON file.
    #[error("failed to parse motion preset JSON at {path}: {source}")]
    MotionJson {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    /// Filesystem watcher failed to start or register a directory.
    #[error("configuration file watcher error: {0}")]
    Watcher(#[from] notify::Error),
}
