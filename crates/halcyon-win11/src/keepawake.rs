//! Windows 11 execution-state awake inhibitor (`keepawake` Bar widget & timed expiry controller).

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tracing::info;

/// Preset duration modes supported by the `keepawake` Bar popout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum KeepAwakeDuration {
    #[default]
    Indefinite,
    Minutes(u32),
}

/// Manages Windows `SetThreadExecutionState` cleanly with timed expiry and RAII `Drop` release.
#[derive(Debug)]
pub struct KeepAwakeController {
    enabled: bool,
    duration: KeepAwakeDuration,
    expires_at: Option<Instant>,
}

impl Default for KeepAwakeController {
    fn default() -> Self {
        Self::new()
    }
}

impl KeepAwakeController {
    /// Creates an inactive awake controller.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            enabled: false,
            duration: KeepAwakeDuration::Indefinite,
            expires_at: None,
        }
    }

    /// Returns `true` when display/system sleep is currently inhibited.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Returns the configured duration mode.
    #[must_use]
    pub const fn duration(&self) -> KeepAwakeDuration {
        self.duration
    }

    /// Enables keep-awake for `duration` starting at `now`.
    pub fn enable(&mut self, duration: KeepAwakeDuration, now: Instant) {
        self.enabled = true;
        self.duration = duration;
        self.expires_at = match duration {
            KeepAwakeDuration::Indefinite => None,
            KeepAwakeDuration::Minutes(m) => {
                Some(now + Duration::from_secs(u64::from(m.max(1)) * 60))
            }
        };
        apply_execution_state(true);
        info!(?duration, "enabled Halcyon KeepAwake inhibitor");
    }

    /// Disables keep-awake and restores normal Windows 11 sleep policy.
    pub fn disable(&mut self) {
        if self.enabled {
            self.enabled = false;
            self.expires_at = None;
            apply_execution_state(false);
            info!("disabled Halcyon KeepAwake inhibitor");
        }
    }

    /// Toggles between active (`Indefinite`) and disabled.
    pub fn toggle(&mut self, now: Instant) -> bool {
        if self.enabled {
            self.disable();
        } else {
            self.enable(KeepAwakeDuration::Indefinite, now);
        }
        self.enabled
    }

    /// Evaluates timed expiration at `now`; returns `true` if state changed (expired).
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.expires_at.is_some_and(|d| self.enabled && now >= d) {
            self.disable();
            return true;
        }
        false
    }

    /// Returns remaining countdown duration when active on a timed schedule.
    #[must_use]
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        if !self.enabled {
            return None;
        }
        self.expires_at.map(|d| d.saturating_duration_since(now))
    }
}

impl Drop for KeepAwakeController {
    fn drop(&mut self) {
        if self.enabled {
            apply_execution_state(false);
        }
    }
}

fn apply_execution_state(inhibit: bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        let flags = if inhibit {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: `SetThreadExecutionState` updates only the calling thread's sleep inhibition flags.
        unsafe {
            let _ = SetThreadExecutionState(flags);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = inhibit;
    }
}
