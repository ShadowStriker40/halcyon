//! Configuration, state, cache, and portable-mode path resolution.

use std::path::{Path, PathBuf};

use crate::error::ConfigError;

/// Sentinel filename placed alongside `halcyon.exe` to activate zero-registry portable mode.
pub const PORTABLE_FLAG_FILENAME: &str = "portable.flag";

/// Resolved filesystem layout for a Halcyon runtime instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalcyonPaths {
    /// Whether the app is operating in portable mode (storing all files beside the executable).
    pub portable: bool,
    /// Directory storing `config.toml` and `keybinds.toml`.
    pub config_dir: PathBuf,
    /// Directory storing runtime state (`restore-journal.json`, `active-scheme.json`, notes).
    pub state_dir: PathBuf,
    /// Directory storing generated wallpaper thumbnails and shader caches.
    pub cache_dir: PathBuf,
    /// Directory storing user-installed plugins.
    pub plugins_dir: PathBuf,
    /// Path to `config.toml`.
    pub config_file: PathBuf,
    /// Path to the crash-safe Windows OS restoration journal.
    pub restore_journal_file: PathBuf,
}

impl HalcyonPaths {
    /// Resolves paths automatically: if `portable.flag` exists next to `exe_dir`,
    /// uses portable subdirectories under `exe_dir`; otherwise uses `%APPDATA%\Halcyon`
    /// and `%LOCALAPPDATA%\Halcyon`.
    pub fn discover(exe_dir: Option<&Path>) -> Result<Self, ConfigError> {
        if let Some(dir) = exe_dir {
            if dir.join(PORTABLE_FLAG_FILENAME).is_file() {
                return Ok(Self::portable_in(dir));
            }
        }
        Self::installed_default()
    }

    /// Forces portable layout rooted at `root_dir`.
    #[must_use]
    pub fn portable_in(root_dir: &Path) -> Self {
        let config_dir = root_dir.join("config");
        let state_dir = root_dir.join("state");
        let cache_dir = root_dir.join("cache");
        let plugins_dir = root_dir.join("plugins");
        let config_file = config_dir.join("config.toml");
        let restore_journal_file = state_dir.join("restore-journal.json");

        Self {
            portable: true,
            config_dir,
            state_dir,
            cache_dir,
            plugins_dir,
            config_file,
            restore_journal_file,
        }
    }

    /// Standard Windows installed layout (`%APPDATA%\Halcyon` and `%LOCALAPPDATA%\Halcyon`).
    pub fn installed_default() -> Result<Self, ConfigError> {
        let roaming = dirs::config_dir().ok_or_else(|| {
            ConfigError::PathResolution("OS roaming config directory unavailable".to_string())
        })?;
        let local = dirs::data_local_dir().unwrap_or_else(|| roaming.clone());
        let cache_base = dirs::cache_dir().unwrap_or_else(|| local.clone());

        let config_dir = roaming.join("Halcyon");
        let state_dir = local.join("Halcyon").join("state");
        let cache_dir = cache_base.join("Halcyon").join("cache");
        let plugins_dir = local.join("Halcyon").join("plugins");
        let config_file = config_dir.join("config.toml");
        let restore_journal_file = state_dir.join("restore-journal.json");

        Ok(Self {
            portable: false,
            config_dir,
            state_dir,
            cache_dir,
            plugins_dir,
            config_file,
            restore_journal_file,
        })
    }

    /// Ensures all required directories exist on disk.
    pub fn ensure_dirs(&self) -> Result<(), ConfigError> {
        for dir in [
            &self.config_dir,
            &self.state_dir,
            &self.cache_dir,
            &self.plugins_dir,
        ] {
            std::fs::create_dir_all(dir).map_err(|source| ConfigError::Io {
                path: dir.clone(),
                source,
            })?;
        }
        Ok(())
    }
}
