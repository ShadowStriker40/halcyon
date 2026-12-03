//! Expressive 6-point motion presets and cubic-bezier curve evaluation.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::ConfigError;

/// Built-in motion feel profiles mirroring the 4 curated JSON animation presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum MotionPreset {
    /// Velvety glide with subtle cushion (`520ms` spatial, `1.05` overshoot).
    #[default]
    ButterySilk,
    /// Instantaneous crisp response without overshoot (`320ms` spatial).
    SnappyTactile,
    /// Lively physical spring recoil (`480ms` spatial, `1.32`–`1.45` overshoot).
    SpringBouncy,
    /// Deep sweeping float suited for ultrawide displays (`620ms` spatial).
    CinematicGlider,
    /// User-defined curves and durations.
    Custom,
}

/// Six-element cubic-bezier specification `[x1, y1, x2, y2, end_x, end_y]`.
pub type ExpressiveCurve = [f32; 6];

/// Complete set of 6 Material 3 Expressive motion curves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionCurves {
    pub expressive_default_spatial: ExpressiveCurve,
    pub expressive_fast_spatial: ExpressiveCurve,
    pub expressive_slow_spatial: ExpressiveCurve,
    pub expressive_default_effects: ExpressiveCurve,
    pub expressive_fast_effects: ExpressiveCurve,
    pub expressive_slow_effects: ExpressiveCurve,
}

/// Durations in milliseconds matching the 6 expressive curves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionDurations {
    pub expressive_default_spatial: u32,
    pub expressive_fast_spatial: u32,
    pub expressive_slow_spatial: u32,
    pub expressive_default_effects: u32,
    pub expressive_fast_effects: u32,
    pub expressive_slow_effects: u32,
}

/// Complete resolved motion profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionProfile {
    pub name: String,
    pub description: String,
    pub curves: MotionCurves,
    pub durations: MotionDurations,
}

#[derive(Debug, Deserialize)]
struct PresetFileWrapper {
    name: String,
    description: String,
    appearance: PresetAppearanceBlock,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PresetAppearanceBlock {
    curves: MotionCurves,
    anim_durations: MotionDurations,
}

impl MotionProfile {
    /// Returns the built-in parameters for any standard `MotionPreset`.
    #[must_use]
    pub fn from_preset(preset: MotionPreset) -> Self {
        match preset {
            MotionPreset::ButterySilk | MotionPreset::Custom => Self {
                name: "Buttery Silk".to_string(),
                description: "Velvety glide with gentle cushion".to_string(),
                curves: MotionCurves {
                    expressive_default_spatial: [0.05, 0.90, 0.10, 1.05, 1.0, 1.0],
                    expressive_fast_spatial: [0.10, 0.95, 0.15, 1.08, 1.0, 1.0],
                    expressive_slow_spatial: [0.05, 0.85, 0.10, 1.02, 1.0, 1.0],
                    expressive_default_effects: [0.16, 1.00, 0.30, 1.00, 1.0, 1.0],
                    expressive_fast_effects: [0.20, 0.90, 0.30, 1.00, 1.0, 1.0],
                    expressive_slow_effects: [0.15, 1.00, 0.25, 1.00, 1.0, 1.0],
                },
                durations: MotionDurations {
                    expressive_default_spatial: 520,
                    expressive_fast_spatial: 360,
                    expressive_slow_spatial: 680,
                    expressive_default_effects: 220,
                    expressive_fast_effects: 160,
                    expressive_slow_effects: 320,
                },
            },
            MotionPreset::SnappyTactile => Self {
                name: "Snappy Tactile".to_string(),
                description: "Crisp, instantaneous response without overshoot".to_string(),
                curves: MotionCurves {
                    expressive_default_spatial: [0.10, 1.00, 0.10, 1.00, 1.0, 1.0],
                    expressive_fast_spatial: [0.08, 1.00, 0.10, 1.00, 1.0, 1.0],
                    expressive_slow_spatial: [0.15, 1.00, 0.15, 1.00, 1.0, 1.0],
                    expressive_default_effects: [0.00, 0.00, 0.20, 1.00, 1.0, 1.0],
                    expressive_fast_effects: [0.00, 0.00, 0.15, 1.00, 1.0, 1.0],
                    expressive_slow_effects: [0.05, 0.00, 0.20, 1.00, 1.0, 1.0],
                },
                durations: MotionDurations {
                    expressive_default_spatial: 320,
                    expressive_fast_spatial: 220,
                    expressive_slow_spatial: 420,
                    expressive_default_effects: 140,
                    expressive_fast_effects: 100,
                    expressive_slow_effects: 200,
                },
            },
            MotionPreset::SpringBouncy => Self {
                name: "Spring Bouncy".to_string(),
                description: "Lively tactile spring bounce with physical recoil".to_string(),
                curves: MotionCurves {
                    expressive_default_spatial: [0.18, 1.32, 0.25, 1.00, 1.0, 1.0],
                    expressive_fast_spatial: [0.22, 1.45, 0.18, 0.95, 1.0, 1.0],
                    expressive_slow_spatial: [0.20, 1.25, 0.30, 1.00, 1.0, 1.0],
                    expressive_default_effects: [0.25, 1.00, 0.30, 1.00, 1.0, 1.0],
                    expressive_fast_effects: [0.20, 0.95, 0.30, 1.00, 1.0, 1.0],
                    expressive_slow_effects: [0.25, 1.00, 0.35, 1.00, 1.0, 1.0],
                },
                durations: MotionDurations {
                    expressive_default_spatial: 480,
                    expressive_fast_spatial: 340,
                    expressive_slow_spatial: 620,
                    expressive_default_effects: 200,
                    expressive_fast_effects: 150,
                    expressive_slow_effects: 280,
                },
            },
            MotionPreset::CinematicGlider => Self {
                name: "Cinematic Glider".to_string(),
                description: "Deep, sweeping float for large displays".to_string(),
                curves: MotionCurves {
                    expressive_default_spatial: [0.08, 0.85, 0.15, 1.02, 1.0, 1.0],
                    expressive_fast_spatial: [0.12, 0.90, 0.20, 1.04, 1.0, 1.0],
                    expressive_slow_spatial: [0.05, 0.80, 0.10, 1.00, 1.0, 1.0],
                    expressive_default_effects: [0.10, 0.90, 0.25, 1.00, 1.0, 1.0],
                    expressive_fast_effects: [0.12, 0.85, 0.25, 1.00, 1.0, 1.0],
                    expressive_slow_effects: [0.08, 0.95, 0.20, 1.00, 1.0, 1.0],
                },
                durations: MotionDurations {
                    expressive_default_spatial: 620,
                    expressive_fast_spatial: 420,
                    expressive_slow_spatial: 820,
                    expressive_default_effects: 260,
                    expressive_fast_effects: 180,
                    expressive_slow_effects: 380,
                },
            },
        }
    }

    /// Loads a motion preset directly from one of the `assets/animations/*.json` files.
    pub fn load_json(path: &Path) -> Result<Self, ConfigError> {
        let raw = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let parsed: PresetFileWrapper =
            serde_json::from_str(&raw).map_err(|source| ConfigError::MotionJson {
                path: path.to_path_buf(),
                source,
            })?;
        Ok(Self {
            name: parsed.name,
            description: parsed.description,
            curves: parsed.appearance.curves,
            durations: parsed.appearance.anim_durations,
        })
    }
}

/// Evaluates a cubic-bezier easing curve `[x1, y1, x2, y2, _, _]` at normalized time `t` in `[0, 1]`.
/// Uses Newton-Raphson iteration with bisection fallback for monotonic precision.
#[must_use]
pub fn sample_cubic_bezier(curve: ExpressiveCurve, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }

    let x1 = curve[0].clamp(0.0, 1.0);
    let y1 = curve[1];
    let x2 = curve[2].clamp(0.0, 1.0);
    let y2 = curve[3];

    let ax = 3.0 * x1 - 3.0 * x2 + 1.0;
    let bx = 3.0 * x2 - 6.0 * x1;
    let cx = 3.0 * x1;

    let ay = 3.0 * y1 - 3.0 * y2 + 1.0;
    let by = 3.0 * y2 - 6.0 * y1;
    let cy = 3.0 * y1;

    let sample_x = |u: f32| ((ax * u + bx) * u + cx) * u;
    let sample_dx = |u: f32| (3.0 * ax * u + 2.0 * bx) * u + cx;
    let sample_y = |u: f32| ((ay * u + by) * u + cy) * u;

    // Newton-Raphson pass
    let mut u = t;
    for _ in 0..8 {
        let err = sample_x(u) - t;
        if err.abs() < 1e-5 {
            return sample_y(u);
        }
        let d = sample_dx(u);
        if d.abs() < 1e-6 {
            break;
        }
        u = (u - err / d).clamp(0.0, 1.0);
    }

    // Bisection fallback
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    u = t;
    for _ in 0..16 {
        let x = sample_x(u);
        if (x - t).abs() < 1e-5 {
            break;
        }
        if t > x {
            lo = u;
        } else {
            hi = u;
        }
        u = 0.5 * (lo + hi);
    }
    sample_y(u)
}
