---
title: "01 — Liquid Frame, SDF Fillets, Blur & Special Shaders"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [shaders, wgsl, architecture, gpu]
---

# 01 — Liquid Frame, SDF Fillets, Blur & Special Shaders

Related: [[02-motion-and-theming]], [[03-adaptive-gpu-and-power-governor]], [[halcyon-ui]]

## 1. Exact Circular-Arc Liquid Smooth Minimum (`smin`)
Halcyon replaces mushy polynomial metaballs with a **true circular-arc tangent fillet** of radius `k`:
```wgsl
fn smin_circular(a: f32, b: f32, k: f32) -> f32 {
    return max(k, min(a, b)) - length(max(vec2<f32>(k) - vec2<f32>(a, b), vec2<f32>(0.0)));
}
```
- Deviates from `min(a, b)` **only** inside the corner quadrant where both `a < k` and `b < k`.
- Maximum blend depth at `a == b` is `(sqrt(2) - 1) * k`.
- Produces crisp line-meets-arc architectural fillets identical to high-precision industrial design.

## 2. Outer Screen Frame (`smax_sharp_a`) & Border Sink Pockets
- **Outer Box:** Flush to monitor coordinates `(0, 0)..(W, H)` with sharp boundary (`smax_sharp_a`) so zero gap leaks along screen edges.
- **Inner Viewport Cutout:** `sd_rounded_box` of radius `frame_radius` (default `22px`) inset by `(border_left, border_top, border_right, border_bottom)`.
- **Border Sink Onset:** When any drawer (`Launcher`, `Dashboard`, `Sidebar`, `Utilities`, `OSD`) slides through the frame wall, the inner frame wall recedes smoothly ahead of it using:
  `pre_off = smooth_factor * (2.0 - sqrt(2.0)) * 0.5`
  preventing inward corner dents while maintaining convex organic continuity.
- **Thickness Clamp:** `k_frame = clamp(min(smooth_factor, min_border_thickness - 1.0), 1.0, smooth_factor)` prevents the sharp outer box from bleeding onto thin inner frame corners.
- **Anti-Aliasing:** Screen-space derivative coverage `fw = fwidth(merged_sdf); alpha = 1.0 - smoothstep(-fw, fw, merged_sdf)`.

## 3. Smoked-Quartz DirectComposition Dual-Kawase Blur
Unlike Wayland's 100-strip rectangular `BlurMask` approximation, Halcyon on Windows 11 renders onto a `WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED` DirectComposition surface:
1. Downsample pass (half-res / quarter-res depending on `halcyon-gpu::RenderBudget::blur_passes`) using 5-tap Kawase kernel.
2. Upsample pass using 8-tap weighted Kawase kernel.
3. Composite clipped strictly to `alpha` from `liquid_frame.wgsl`, tinted with OKLCH `surface_container` (`0.72` opacity), plus a `1px` top-inner specular hairline (`rgba(255,255,255,0.08)`) and `1.5%` high-frequency monochromatic film grain to eliminate gradient banding.

## 4. Material 3 Morphing Desktop Shapes & Bad Apple Material Mask
- **M3 Shapes (`m3_shapes.wgsl`):** Signed-distance polar modulation smoothly morphing between `Clover4`, `Squircle`, `Flower8`, `Starburst10`, and `Pentagon` (used on desktop & lock screen avatar/password feedback).
- **Bad Apple Material Mask (`badapple_mask.wgsl`):** Aspect-ratio-preserving video UV projection (`screen_ratio` vs `video_ratio`, sampling corner `(0.01, 0.01)` for letterbox fill) modulating shell material alpha by `(1.0 - mask.r)` while preserving live backdrop blur and drop shadows.
