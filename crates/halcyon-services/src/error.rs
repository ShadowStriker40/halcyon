//! Typed service errors for network, filesystem, and serialization boundaries.

use std::path::PathBuf;

use thiserror::Error;

/// Error type returned by async desktop service providers.
#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("HTTP request failed: {0}")]
    Http(#[source] Box<reqwest::Error>),

    #[error("service I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON payload decode failed: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid upstream service response: {0}")]
    InvalidResponse(String),
}

impl From<reqwest::Error> for ServiceError {
    fn from(err: reqwest::Error) -> Self {
        Self::Http(Box::new(err))
    }
}
