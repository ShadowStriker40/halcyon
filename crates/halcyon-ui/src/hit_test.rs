//! CPU-side exact SDF mirror of `liquid_frame.wgsl` powering dynamic `WM_NCHITTEST`
//! click-through passthrough (`HTCLIENT` over shell surfaces, `HTTRANSPARENT` over open desktop).

use serde::{Deserialize, Serialize};

/// A single active shell surface rectangle (Bar, Dock, Drawer, Popout, OSD).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HitRect {
    pub center_x: f32,
    pub center_y: f32,
    pub half_w: f32,
    pub half_h: f32,
    /// Per-corner radii `(top_right, bottom_right, bottom_left, top_left)`.
    pub radii: [f32; 4],
}

/// Complete hit-test scene matching the active GPU uniform buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiquidHitScene {
    pub screen_w: f32,
    pub screen_h: f32,
    pub smooth_k: f32,
    pub frame_enabled: bool,
    pub frame_borders: [f32; 4], // left, right, top, bottom
    pub frame_inner_radius: f32,
    pub rects: Vec<HitRect>,
}

/// Evaluates whether a screen coordinate `(px, py)` hits any Halcyon chrome or extruding drawer.
/// Returns `true` -> `HTCLIENT` (consume pointer), `false` -> `HTTRANSPARENT` (click passes through).
#[must_use]
pub fn hit_test_point(scene: &LiquidHitScene, px: f32, py: f32) -> bool {
    evaluate_scene_sdf(scene, px, py) <= 0.0
}

/// Evaluates the exact signed distance (<= 0.0 means inside Halcyon UI chrome).
#[must_use]
pub fn evaluate_scene_sdf(scene: &LiquidHitScene, px: f32, py: f32) -> f32 {
    let k = scene.smooth_k;
    let mut merged = 1e6_f32;

    for r in &scene.rects {
        let d = sd_rounded_box4(
            px - r.center_x,
            py - r.center_y,
            r.half_w,
            r.half_h,
            r.radii,
        );
        merged = smin_circular(merged, d, k);
    }

    if scene.frame_enabled {
        let [bl, br, bt, bb] = scene.frame_borders;
        let outer_hw = scene.screen_w * 0.5;
        let outer_hh = scene.screen_h * 0.5;
        let d_outer = sd_box(px - outer_hw, py - outer_hh, outer_hw, outer_hh) - 1.0;

        let inner_w = (scene.screen_w - bl - br).max(2.0);
        let inner_h = (scene.screen_h - bt - bb).max(2.0);
        let inner_cx = bl + inner_w * 0.5;
        let inner_cy = bt + inner_h * 0.5;
        let r = scene.frame_inner_radius;
        let d_inner = sd_rounded_box4(
            px - inner_cx,
            py - inner_cy,
            inner_w * 0.5,
            inner_h * 0.5,
            [r; 4],
        );
        let d_frame = d_outer.max(-d_inner);
        merged = smin_circular(merged, d_frame, k);
    }

    merged
}

/// True circular-arc smooth minimum identical to `liquid_frame.wgsl`.
#[must_use]
pub fn smin_circular(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.001 {
        return a.min(b);
    }
    let dx = (k - a).max(0.0);
    let dy = (k - b).max(0.0);
    k.max(a.min(b)) - (dx * dx + dy * dy).sqrt()
}

fn sd_box(px: f32, py: f32, hw: f32, hh: f32) -> f32 {
    let dx = px.abs() - hw;
    let dy = py.abs() - hh;
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0)
}

fn sd_rounded_box4(px: f32, py: f32, hw: f32, hh: f32, r4: [f32; 4]) -> f32 {
    let (r0, r1) = if px > 0.0 {
        (r4[0], r4[1])
    } else {
        (r4[3], r4[2])
    };
    let r = if py > 0.0 { r1 } else { r0 };
    let qx = px.abs() - hw + r;
    let qy = py.abs() - hh + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    qx.max(qy).min(0.0) + (ox * ox + oy * oy).sqrt() - r
}
