//! `halcyon-ui` — WGSL Liquid Quartz shaders, GPU uniform layouts, interruptible spring
//! physics, and exact CPU SDF hit-test mirror for Windows 11 `WM_NCHITTEST`.

#![deny(unsafe_code)]

pub mod hit_test;
pub mod spring;

use bytemuck::{Pod, Zeroable};

pub use hit_test::{evaluate_scene_sdf, hit_test_point, smin_circular, HitRect, LiquidHitScene};
pub use spring::Spring1D;

/// Embedded WGSL source for the Liquid Quartz screen frame & extruding drawer SDF shader.
pub const LIQUID_FRAME_WGSL: &str = include_str!("shaders/liquid_frame.wgsl");

/// Embedded WGSL source for the 2-pass Dual-Kawase smoked-quartz backdrop blur shader.
pub const KAWASE_BLUR_WGSL: &str = include_str!("shaders/kawase_blur.wgsl");

/// Embedded WGSL source for the optional Bad Apple luminance UI material mask shader.
pub const BADAPPLE_MASK_WGSL: &str = include_str!("shaders/badapple_mask.wgsl");

/// Per-rect GPU uniform matching `LiquidRectUniform` in `liquid_frame.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct LiquidRectUniform {
    pub center_half: [f32; 4],
    pub radii: [f32; 4],
    pub motion_props: [f32; 4],
}

/// Complete scene GPU uniform matching `LiquidFrameUniforms` in `liquid_frame.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct LiquidFrameUniforms {
    pub screen_size: [f32; 2],
    pub smooth_factor: f32,
    pub rect_count: u32,
    pub surface_color: [f32; 4],
    pub specular_color: [f32; 4],
    pub frame_borders: [f32; 4],
    pub frame_params: [f32; 4],
    pub rects: [LiquidRectUniform; 16],
}

impl Default for LiquidFrameUniforms {
    fn default() -> Self {
        Self {
            screen_size: [1920.0, 1080.0],
            smooth_factor: 24.0,
            rect_count: 0,
            surface_color: [0.043, 0.055, 0.078, 0.72],
            specular_color: [1.0, 1.0, 1.0, 0.08],
            frame_borders: [44.0, 8.0, 8.0, 8.0],
            frame_params: [22.0, 1.0, 0.015, 0.0],
            rects: [LiquidRectUniform::default(); 16],
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_and_reverses_smoothly_midflight() {
        let mut s = Spring1D::new(0.0, 380.0, 32.0);
        s.set_target(1.0);
        for _ in 0..10 {
            s.step(1.0 / 120.0);
        }
        assert!(s.value > 0.1 && s.velocity > 0.0);

        // Mid-flight reversal preserves velocity momentarily before turning cleanly back to 0.
        s.set_target(0.0);
        for _ in 0..120 {
            if !s.step(1.0 / 120.0) {
                break;
            }
        }
        assert!(s.is_settled());
        assert_eq!(s.value, 0.0);
    }

    #[test]
    fn hit_test_catches_frame_and_drawer_while_passing_center_clicks_through() {
        let scene = LiquidHitScene {
            screen_w: 1920.0,
            screen_h: 1080.0,
            smooth_k: 24.0,
            frame_enabled: true,
            frame_borders: [44.0, 8.0, 8.0, 8.0],
            frame_inner_radius: 22.0,
            rects: vec![HitRect {
                center_x: 960.0,
                center_y: 120.0,
                half_w: 240.0,
                half_h: 110.0,
                radii: [20.0; 4],
            }],
        };

        // Left Bar (x = 20) catches pointer.
        assert!(hit_test_point(&scene, 20.0, 540.0));
        // Top Dashboard drawer catches pointer.
        assert!(hit_test_point(&scene, 960.0, 120.0));
        // Open center desktop passes clicks through cleanly (HTTRANSPARENT).
        assert!(!hit_test_point(&scene, 960.0, 600.0));
    }

    #[test]
    fn embedded_wgsl_shaders_are_non_empty() {
        assert!(LIQUID_FRAME_WGSL.contains("fn smin_circular"));
        assert!(KAWASE_BLUR_WGSL.contains("fn fs_upsample"));
        assert!(BADAPPLE_MASK_WGSL.contains("fn fs_main"));
    }
}
