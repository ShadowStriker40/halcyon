//! Transactional crash-safe OS restoration journal (`restore-journal.json`).
//!
//! Written atomically *before* Halcyon hides a Windows taskbar, reserves workareas,
//! or modifies `Winlogon\Shell` so `Ctrl+Shift+Alt+R` or unclean-crash recovery
//! can always restore stock Windows 11 with 100% fidelity.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use halcyon_config::ShellTakeoverMode;

use crate::error::Win11Error;
use crate::workarea::PixelRect;

/// Original monitor workarea captured before Halcyon applied frame/bar insets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedMonitorWorkArea {
    pub device_name: String,
    pub original_work_area: PixelRect,
}

fn default_true() -> bool {
    true
}

/// Persistent snapshot of pre-Halcyon Windows 11 shell state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreJournalState {
    /// True while Halcyon actively holds cloaked Windows UI state.
    pub active_session: bool,
    /// Takeover mode that was active when journaled.
    pub takeover_mode: ShellTakeoverMode,
    /// UTC timestamp when the session began.
    pub started_at: DateTime<Utc>,
    /// Whether the primary Windows taskbar (`Shell_TrayWnd`) was visible before cloaking.
    pub primary_taskbar_was_visible: bool,
    /// Number of secondary taskbars cloaked across multi-monitor setups.
    pub secondary_taskbars_cloaked: usize,
    /// Original `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell` value if changed.
    pub original_winlogon_shell: Option<String>,
    /// Whether `Winlogon\Shell` was modified by Halcyon.
    pub modified_winlogon_shell: bool,
    /// Saved pre-Halcyon monitor workareas.
    pub saved_workareas: Vec<SavedMonitorWorkArea>,
    /// HWNDs cloaked on inactive virtual workspaces (guaranteed uncloaked on restore/crash).
    #[serde(default)]
    pub cloaked_workspace_hwnds: Vec<usize>,
    /// Whether Windows desktop icons (`SysListView32`) were visible prior to Halcyon toggling them.
    #[serde(default = "default_true")]
    pub desktop_icons_were_visible: bool,
}

impl Default for RestoreJournalState {
    fn default() -> Self {
        Self {
            active_session: false,
            takeover_mode: ShellTakeoverMode::DeepCloak,
            started_at: Utc::now(),
            primary_taskbar_was_visible: true,
            secondary_taskbars_cloaked: 0,
            original_winlogon_shell: None,
            modified_winlogon_shell: false,
            saved_workareas: Vec::new(),
            cloaked_workspace_hwnds: Vec::new(),
            desktop_icons_were_visible: true,
        }
    }
}

/// File-backed transactional journal manager.
#[derive(Debug, Clone)]
pub struct RestoreJournal {
    path: PathBuf,
}

impl RestoreJournal {
    /// Binds a journal to `path` (e.g., `paths.restore_journal_file`).
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Returns the path on disk.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads existing journal state if present.
    pub fn load(&self) -> Result<Option<RestoreJournalState>, Win11Error> {
        if !self.path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&self.path).map_err(|source| Win11Error::JournalIo {
            path: self.path.clone(),
            source,
        })?;
        let state: RestoreJournalState = serde_json::from_str(&raw)?;
        Ok(Some(state))
    }

    /// Atomically persists `state` to disk prior to performing OS mutations.
    pub fn record(&self, state: &RestoreJournalState) -> Result<(), Win11Error> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Win11Error::JournalIo {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let json = serde_json::to_string_pretty(state)?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|source| Win11Error::JournalIo {
            path: tmp.clone(),
            source,
        })?;
        if self.path.exists() {
            std::fs::remove_file(&self.path).map_err(|source| Win11Error::JournalIo {
                path: self.path.clone(),
                source,
            })?;
        }
        std::fs::rename(&tmp, &self.path).map_err(|source| Win11Error::JournalIo {
            path: self.path.clone(),
            source,
        })?;
        info!(path = %self.path.display(), active = state.active_session, "recorded Windows restore journal");
        Ok(())
    }

    /// Returns `true` if a prior Halcyon session exited uncleanly without restoring Windows UI.
    pub fn needs_crash_recovery(&self) -> Result<bool, Win11Error> {
        Ok(self.load()?.is_some_and(|s| s.active_session))
    }

    /// Persists the current set of HWNDs cloaked on inactive virtual workspaces so crash recovery
    /// or `Ctrl+Shift+Alt+R` Panic Restore always makes 100% of user windows visible again.
    pub fn update_cloaked_workspace_hwnds(&self, hwnds: &[usize]) -> Result<(), Win11Error> {
        let mut state = self.load()?.unwrap_or_default();
        if state.cloaked_workspace_hwnds == hwnds {
            return Ok(());
        }
        state.cloaked_workspace_hwnds = hwnds.to_vec();
        self.record(&state)
    }

    /// Marks the session cleanly restored and inactive.
    pub fn mark_restored(&self) -> Result<(), Win11Error> {
        let mut state = self.load()?.unwrap_or_default();
        if state.active_session {
            warn!("clearing active_session flag in restore journal after clean restore");
        }
        state.active_session = false;
        state.modified_winlogon_shell = false;
        state.secondary_taskbars_cloaked = 0;
        state.cloaked_workspace_hwnds.clear();
        self.record(&state)
    }
}
