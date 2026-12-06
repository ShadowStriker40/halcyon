//! Pomodoro & countdown timer engine for the Halcyon Utilities Drawer.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Quick countdown & Pomodoro timer presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerPresetKind {
    OneMin,
    FiveMin,
    TenMin,
    PomodoroFocus25,
    DeepWork45,
}

impl TimerPresetKind {
    /// Complete ordered preset catalog.
    pub const ALL: &'static [Self] = &[
        Self::OneMin,
        Self::FiveMin,
        Self::TenMin,
        Self::PomodoroFocus25,
        Self::DeepWork45,
    ];

    /// Total duration in seconds.
    #[must_use]
    pub const fn duration_secs(self) -> u32 {
        match self {
            Self::OneMin => 60,
            Self::FiveMin => 5 * 60,
            Self::TenMin => 10 * 60,
            Self::PomodoroFocus25 => 25 * 60,
            Self::DeepWork45 => 45 * 60,
        }
    }

    /// Compact pill label for UI buttons.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OneMin => "1m",
            Self::FiveMin => "5m",
            Self::TenMin => "10m",
            Self::PomodoroFocus25 => "25m",
            Self::DeepWork45 => "45m",
        }
    }
}

/// Emitted once when an active countdown reaches `00:00`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerCompletedEvent {
    pub label: String,
    pub duration_secs: u32,
}

/// Deterministic countdown & Pomodoro state controller.
#[derive(Debug, Clone)]
pub struct TimersController {
    label: String,
    total_secs: u32,
    remaining_when_paused: Duration,
    running: bool,
    started_at: Option<Instant>,
    completed_count: u32,
}

impl Default for TimersController {
    fn default() -> Self {
        Self::new()
    }
}

impl TimersController {
    /// Initializes with a 25-minute Pomodoro Focus timer paused and ready.
    #[must_use]
    pub fn new() -> Self {
        let secs = TimerPresetKind::PomodoroFocus25.duration_secs();
        Self {
            label: "Focus Timer".to_string(),
            total_secs: secs,
            remaining_when_paused: Duration::from_secs(u64::from(secs)),
            running: false,
            started_at: None,
            completed_count: 0,
        }
    }

    /// Selects a built-in duration preset and resets the countdown cleanly.
    pub fn select_preset(&mut self, preset: TimerPresetKind) {
        let secs = preset.duration_secs();
        self.label = match preset {
            TimerPresetKind::PomodoroFocus25 => "Pomodoro Focus".to_string(),
            TimerPresetKind::DeepWork45 => "Deep Work".to_string(),
            _ => format!("{} Timer", preset.label()),
        };
        self.total_secs = secs;
        self.remaining_when_paused = Duration::from_secs(u64::from(secs));
        self.running = false;
        self.started_at = None;
    }

    /// Adjusts timer length by signed seconds (e.g. `+60` or `-60`), clamped to `30s..=3h`.
    pub fn adjust_seconds(&mut self, delta_secs: i32, now: Instant) {
        let current = self.remaining_duration(now).as_secs() as i64;
        let next = (current + i64::from(delta_secs)).clamp(30, 3 * 3600) as u32;
        self.remaining_when_paused = Duration::from_secs(u64::from(next));
        self.total_secs = self.total_secs.max(next);
        if self.running {
            self.started_at = Some(now);
        }
    }

    /// Toggles running vs paused state.
    pub fn toggle_start_pause(&mut self, now: Instant) {
        if self.running {
            self.remaining_when_paused = self.remaining_duration(now);
            self.running = false;
            self.started_at = None;
        } else {
            if self.remaining_when_paused.is_zero() {
                self.remaining_when_paused =
                    Duration::from_secs(u64::from(self.total_secs.max(60)));
            }
            self.running = true;
            self.started_at = Some(now);
        }
    }

    /// Resets countdown back to `total_secs` and pauses.
    pub fn reset(&mut self) {
        self.remaining_when_paused = Duration::from_secs(u64::from(self.total_secs));
        self.running = false;
        self.started_at = None;
    }

    /// Returns whether the countdown is actively ticking.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.running
    }

    /// Returns active timer label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Total completed timer sessions since shell startup.
    #[must_use]
    pub const fn completed_count(&self) -> u32 {
        self.completed_count
    }

    /// Computes remaining duration at `now`.
    #[must_use]
    pub fn remaining_duration(&self, now: Instant) -> Duration {
        if let (true, Some(start)) = (self.running, self.started_at) {
            let elapsed = now.saturating_duration_since(start);
            self.remaining_when_paused.saturating_sub(elapsed)
        } else {
            self.remaining_when_paused
        }
    }

    /// Remaining whole seconds (ceiling so `0.4s` shows `00:01` until done).
    #[must_use]
    pub fn remaining_secs(&self, now: Instant) -> u32 {
        let rem = self.remaining_duration(now);
        let secs = rem.as_secs() as u32;
        if rem.subsec_nanos() > 0 {
            secs.saturating_add(1)
        } else {
            secs
        }
    }

    /// Completion fraction `0.0..=1.0` (`1.0` when finished).
    #[must_use]
    pub fn progress(&self, now: Instant) -> f32 {
        if self.total_secs == 0 {
            return 1.0;
        }
        let rem = self.remaining_duration(now).as_secs_f32();
        (1.0 - rem / self.total_secs as f32).clamp(0.0, 1.0)
    }

    /// Advances state and returns `Some(TimerCompletedEvent)` on exact completion.
    pub fn tick(&mut self, now: Instant) -> Option<TimerCompletedEvent> {
        if !self.running {
            return None;
        }
        if self.remaining_duration(now).is_zero() {
            self.running = false;
            self.started_at = None;
            self.remaining_when_paused = Duration::ZERO;
            self.completed_count = self.completed_count.saturating_add(1);
            return Some(TimerCompletedEvent {
                label: self.label.clone(),
                duration_secs: self.total_secs,
            });
        }
        None
    }

    /// Formats seconds as fixed-width tabular `MM:SS` (or `H:MM:SS` over an hour).
    #[must_use]
    pub fn format_mm_ss(total_secs: u32) -> String {
        let hours = total_secs / 3600;
        let mins = (total_secs % 3600) / 60;
        let secs = total_secs % 60;
        if hours > 0 {
            format!("{hours}:{mins:02}:{secs:02}")
        } else {
            format!("{mins:02}:{secs:02}")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn countdown_ticks_to_completion_and_emits_once() {
        let mut timers = TimersController::new();
        timers.select_preset(TimerPresetKind::OneMin);
        let t0 = Instant::now();
        timers.toggle_start_pause(t0);
        assert!(timers.is_running());
        assert_eq!(timers.remaining_secs(t0 + Duration::from_secs(15)), 45);
        assert!(timers.tick(t0 + Duration::from_secs(30)).is_none());

        let done = timers.tick(t0 + Duration::from_secs(61));
        assert!(done.is_some());
        assert!(!timers.is_running());
        assert_eq!(timers.completed_count(), 1);
        assert!(timers.tick(t0 + Duration::from_secs(62)).is_none());
        assert_eq!(TimersController::format_mm_ss(1500), "25:00");
    }
}
