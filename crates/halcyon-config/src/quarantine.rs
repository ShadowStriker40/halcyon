//! Corrupt configuration quarantine so malformed user edits never crash or lose work.

use std::path::{Path, PathBuf};

use chrono::Utc;

use crate::error::ConfigError;

/// Result of moving a corrupted configuration file into a timestamped backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineRecord {
    pub original_path: PathBuf,
    pub quarantined_path: PathBuf,
    pub reason: String,
}

/// Moves a malformed configuration file aside as `<name>.corrupt.<timestamp>.toml`
/// so the user's edits are preserved while Halcyon boots safely with defaults.
pub fn quarantine_corrupt_file(
    config_path: &Path,
    reason: impl Into<String>,
) -> Result<QuarantineRecord, ConfigError> {
    let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
    let stem = config_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("config");
    let quarantined_name = format!("{stem}.corrupt.{timestamp}.toml");
    let quarantined_path = config_path.with_file_name(quarantined_name);

    std::fs::rename(config_path, &quarantined_path).map_err(|source| ConfigError::Io {
        path: config_path.to_path_buf(),
        source,
    })?;

    Ok(QuarantineRecord {
        original_path: config_path.to_path_buf(),
        quarantined_path,
        reason: reason.into(),
    })
}
