//! Interruptible damped harmonic spring physics solver for 120/240Hz fluid drawer & dock motion.

use serde::{Deserialize, Serialize};

/// 1D interruptible spring preserving velocity when target changes mid-flight.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spring1D {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring1D {
    /// Creates a spring resting at `initial` with given `stiffness` and `damping`.
    #[must_use]
    pub const fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    /// Updates target without resetting velocity (guarantees smooth mid-flight reversals).
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Advances physics by `dt_secs` using stable sub-stepped semi-implicit Euler integration.
    /// Returns `true` if the spring is still in motion (keeps `FramePacer` active).
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let clamped_dt = dt_secs.clamp(0.0, 0.05);
        let substeps = 4;
        let h = clamped_dt / substeps as f32;

        for _ in 0..substeps {
            let force = -self.stiffness * (self.value - self.target) - self.damping * self.velocity;
            self.velocity += force * h;
            self.value += self.velocity * h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    /// Returns `true` once displacement and velocity have converged within sub-pixel tolerance.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.005
    }
}
