//! Event-driven dirty-rect 0-FPS idle frame pacer.
//! Ensures Halcyon consumes 0.0% GPU when no springs, visualizers, or interactions are live.

use std::time::{Duration, Instant};

use crate::governor::RenderBudget;

/// Decision returned by `FramePacer::poll` on every scheduler tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDecision {
    /// Render and present a new GPU frame now.
    PresentNow,
    /// Wait for the specified duration before presenting the next frame.
    SleepFor(Duration),
    /// Scene is completely static — sleep indefinitely until an OS/input/config event wakes us.
    IdleZeroFps,
}

/// Tracks active dirty flags, spring animations, and audio activity to drive 0-FPS idle pacing.
#[derive(Debug, Clone)]
pub struct FramePacer {
    dirty_once: bool,
    active_springs: u32,
    audio_visualizer_active: bool,
    shader_wallpaper_active: bool,
    last_present: Option<Instant>,
}

impl Default for FramePacer {
    fn default() -> Self {
        Self::new()
    }
}

impl FramePacer {
    /// Creates a new pacer requesting an initial boot frame.
    #[must_use]
    pub fn new() -> Self {
        Self {
            dirty_once: true,
            active_springs: 0,
            audio_visualizer_active: false,
            shader_wallpaper_active: false,
            last_present: None,
        }
    }

    /// Marks the compositor dirty for at least one frame (e.g., pointer move, clock minute tick).
    pub fn mark_dirty(&mut self) {
        self.dirty_once = true;
    }

    /// Sets the number of live animating springs/drawers.
    pub fn set_active_springs(&mut self, count: u32) {
        self.active_springs = count;
    }

    /// Sets whether system audio is currently audible and driving the visualizer.
    pub fn set_audio_visualizer_active(&mut self, active: bool) {
        self.audio_visualizer_active = active;
    }

    /// Sets whether an animated/video wallpaper is loaded.
    pub fn set_shader_wallpaper_active(&mut self, active: bool) {
        self.shader_wallpaper_active = active;
    }

    /// Evaluates whether a GPU frame should be presented at `now` under `budget`.
    #[must_use]
    pub fn poll(&self, now: Instant, budget: &RenderBudget) -> FrameDecision {
        // In Gaming Suspended mode, only present if explicitly dirtied (e.g., panic restore overlay).
        if budget.active_fps_cap == 0 {
            return if self.dirty_once {
                FrameDecision::PresentNow
            } else {
                FrameDecision::IdleZeroFps
            };
        }

        let needs_continuous = self.active_springs > 0
            || (self.audio_visualizer_active && budget.visualizer_fps_cap > 0)
            || (self.shader_wallpaper_active && budget.allow_shader_wallpapers);

        if !self.dirty_once && !needs_continuous {
            return if budget.idle_zero_fps {
                FrameDecision::IdleZeroFps
            } else {
                self.pace_for_fps(now, budget.active_fps_cap.min(60))
            };
        }

        if self.dirty_once {
            return FrameDecision::PresentNow;
        }

        let target_fps = if self.active_springs > 0 {
            budget.active_fps_cap
        } else if self.audio_visualizer_active {
            budget.visualizer_fps_cap.min(budget.active_fps_cap)
        } else {
            budget.active_fps_cap.min(60)
        };

        self.pace_for_fps(now, target_fps.max(1))
    }

    /// Records that a frame was just presented at `now`, clearing one-shot dirty flags.
    pub fn record_present(&mut self, now: Instant) {
        self.dirty_once = false;
        self.last_present = Some(now);
    }

    fn pace_for_fps(&self, now: Instant, fps: u32) -> FrameDecision {
        let interval = Duration::from_secs_f64(1.0 / f64::from(fps.max(1)));
        match self.last_present {
            None => FrameDecision::PresentNow,
            Some(prev) => {
                let elapsed = now.saturating_duration_since(prev);
                if elapsed >= interval {
                    FrameDecision::PresentNow
                } else {
                    FrameDecision::SleepFor(interval - elapsed)
                }
            }
        }
    }
}
