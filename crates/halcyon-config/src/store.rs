//! Atomic configuration persistence and live filesystem hot-reload store.

use std::path::Path;
use std::sync::{mpsc, Arc, RwLock};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::{info, warn};

use crate::error::ConfigError;
use crate::paths::HalcyonPaths;
use crate::quarantine::{quarantine_corrupt_file, QuarantineRecord};
use crate::schema::HalcyonConfig;

/// Outcome of loading `config.toml` from disk.
#[derive(Debug, Clone)]
pub struct LoadOutcome {
    pub config: HalcyonConfig,
    pub created_default: bool,
    pub quarantined: Option<QuarantineRecord>,
}

/// Thread-safe configuration manager supporting atomic saves and live reload.
pub struct ConfigStore {
    paths: HalcyonPaths,
    current: Arc<RwLock<HalcyonConfig>>,
}

impl ConfigStore {
    /// Loads configuration from `paths.config_file`, creating defaults if absent
    /// or quarantining corrupt TOML safely without losing user text.
    pub fn open(paths: HalcyonPaths) -> Result<(Self, LoadOutcome), ConfigError> {
        paths.ensure_dirs()?;
        let outcome = load_or_recover(&paths.config_file)?;
        let store = Self {
            paths,
            current: Arc::new(RwLock::new(outcome.config.clone())),
        };
        Ok((store, outcome))
    }

    /// Returns a snapshot of the active configuration.
    #[must_use]
    pub fn snapshot(&self) -> HalcyonConfig {
        match self.current.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Returns the resolved paths backing this store.
    #[must_use]
    pub fn paths(&self) -> &HalcyonPaths {
        &self.paths
    }

    /// Atomically persists `next` to disk (write temp file -> rename) and updates in-memory state.
    pub fn save(&self, next: HalcyonConfig) -> Result<(), ConfigError> {
        write_atomic_toml(&self.paths.config_file, &next)?;
        match self.current.write() {
            Ok(mut guard) => *guard = next,
            Err(poisoned) => *poisoned.into_inner() = next,
        }
        Ok(())
    }

    /// Reloads configuration from disk if valid; ignores invalid partial edits while writing.
    pub fn reload_from_disk(&self) -> Result<HalcyonConfig, ConfigError> {
        let raw =
            std::fs::read_to_string(&self.paths.config_file).map_err(|source| ConfigError::Io {
                path: self.paths.config_file.clone(),
                source,
            })?;
        let parsed: HalcyonConfig =
            toml::from_str(&raw).map_err(|source| ConfigError::TomlParse {
                path: self.paths.config_file.clone(),
                source: Box::new(source),
            })?;
        match self.current.write() {
            Ok(mut guard) => *guard = parsed.clone(),
            Err(poisoned) => *poisoned.into_inner() = parsed.clone(),
        }
        Ok(parsed)
    }

    /// Starts watching `config_dir` for external edits and pushes parsed updates to `tx`.
    pub fn start_watcher(
        &self,
        tx: mpsc::Sender<HalcyonConfig>,
    ) -> Result<RecommendedWatcher, ConfigError> {
        let target_file = self.paths.config_file.clone();
        let shared = Arc::clone(&self.current);

        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(event) = res else {
                return;
            };
            let touched = event.paths.iter().any(|p| p == &target_file);
            if !touched {
                return;
            }
            if let Ok(raw) = std::fs::read_to_string(&target_file) {
                match toml::from_str::<HalcyonConfig>(&raw) {
                    Ok(parsed) => {
                        if let Ok(mut guard) = shared.write() {
                            *guard = parsed.clone();
                        }
                        let _ = tx.send(parsed);
                    }
                    Err(err) => {
                        warn!(error = %err, "ignoring malformed live edit to config.toml");
                    }
                }
            }
        })?;

        watcher.watch(&self.paths.config_dir, RecursiveMode::NonRecursive)?;
        Ok(watcher)
    }
}

fn load_or_recover(config_file: &Path) -> Result<LoadOutcome, ConfigError> {
    if !config_file.exists() {
        let default_cfg = HalcyonConfig::default();
        write_atomic_toml(config_file, &default_cfg)?;
        info!(path = %config_file.display(), "created default Halcyon config.toml");
        return Ok(LoadOutcome {
            config: default_cfg,
            created_default: true,
            quarantined: None,
        });
    }

    let raw = std::fs::read_to_string(config_file).map_err(|source| ConfigError::Io {
        path: config_file.to_path_buf(),
        source,
    })?;

    match toml::from_str::<HalcyonConfig>(&raw) {
        Ok(config) => Ok(LoadOutcome {
            config,
            created_default: false,
            quarantined: None,
        }),
        Err(parse_err) => {
            let reason = parse_err.to_string();
            warn!(path = %config_file.display(), %reason, "quarantining corrupt config.toml");
            let record = quarantine_corrupt_file(config_file, reason)?;
            let default_cfg = HalcyonConfig::default();
            write_atomic_toml(config_file, &default_cfg)?;
            Ok(LoadOutcome {
                config: default_cfg,
                created_default: true,
                quarantined: Some(record),
            })
        }
    }
}

fn write_atomic_toml(target: &Path, cfg: &HalcyonConfig) -> Result<(), ConfigError> {
    let serialized = toml::to_string_pretty(cfg)?;
    let tmp_path = target.with_extension("toml.tmp");
    std::fs::write(&tmp_path, serialized).map_err(|source| ConfigError::Io {
        path: tmp_path.clone(),
        source,
    })?;

    // On Windows, `std::fs::rename` fails if the destination already exists.
    if target.exists() {
        std::fs::remove_file(target).map_err(|source| ConfigError::Io {
            path: target.to_path_buf(),
            source,
        })?;
    }
    std::fs::rename(&tmp_path, target).map_err(|source| ConfigError::Io {
        path: target.to_path_buf(),
        source,
    })?;
    Ok(())
}
