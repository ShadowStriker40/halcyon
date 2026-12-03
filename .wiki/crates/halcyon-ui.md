---
title: "halcyon-ui API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-ui
files: 6
loc: 550
---

# `halcyon-ui` — Public API & Symbol Card

> DX12 WGSL Liquid Quartz shaders (circular smin, Dual-Kawase blur, Bad Apple mask), interruptible spring physics, and SDF WM_NCHITTEST evaluator
> **Internal Dependencies:** [[halcyon-config]], [[halcyon-gpu]], [[halcyon-theme]]
> **External Dependencies:** `bytemuck`, `serde`
> **Size:** 6 files, 550 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-ui/src/hit_test.rs` (94 LOC)
```rust
// L8
pub struct HitRect {
  pub center_x: f32,
  pub center_y: f32,
  pub half_w: f32,
  pub half_h: f32,
  pub radii: [f32; 4],
}
// L19
pub struct LiquidHitScene {
  pub screen_w: f32,
  pub screen_h: f32,
  pub smooth_k: f32,
  pub frame_enabled: bool,
  pub frame_borders: [f32; 4], // left, right, top, bottom
  pub frame_inner_radius: f32,
  pub rects: Vec<HitRect>,
}
// L32
pub fn hit_test_point(scene: &LiquidHitScene, px: f32, py: f32) -> bool
// L38
pub fn evaluate_scene_sdf(scene: &LiquidHitScene, px: f32, py: f32) -> f32
// L68
pub fn smin_circular(a: f32, b: f32, k: f32) -> f32
```

### `crates/halcyon-ui/src/lib.rs` (119 LOC)
```rust
// L6
pub mod hit_test;
// L7
pub mod spring;
// L15
pub const LIQUID_FRAME_WGSL: &str = include_str!("shaders/liquid_frame.wgsl");
// L18
pub const KAWASE_BLUR_WGSL: &str = include_str!("shaders/kawase_blur.wgsl");
// L21
pub const BADAPPLE_MASK_WGSL: &str = include_str!("shaders/badapple_mask.wgsl");
// L26
pub struct LiquidRectUniform {
  pub center_half: [f32; 4],
  pub radii: [f32; 4],
  pub motion_props: [f32; 4],
}
// L35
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
```

### `crates/halcyon-ui/src/spring.rs` (61 LOC)
```rust
// L7
pub struct Spring1D {
  pub value: f32,
  pub target: f32,
  pub velocity: f32,
  pub stiffness: f32,
  pub damping: f32,
}
// L18
pub const fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
  Self {
  value: initial,
  target: initial,
  velocity: 0.0,
  stiffness,
  damping,
  }
}
// L29
pub fn set_target(&mut self, target: f32)
// L35
pub fn step(&mut self, dt_secs: f32) -> bool
// L57
pub fn is_settled(&self) -> bool
```

### `crates/halcyon-ui/src/shaders/badapple_mask.wgsl` (57 LOC)
```wgsl
// L5
struct BadAppleUniforms {
  video_ratio: f32,
  screen_ratio: f32,
  opacity: f32,
  invert_mask: f32,
}
// L21
struct VsOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
}
// L26
@vertex fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut
// L27
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut
// L39
@fragment fn fs_main(in: VsOut) -> @location(0) vec4<f32>
// L40
fn fs_main(in: VsOut) -> @location(0) vec4<f32>
```

### `crates/halcyon-ui/src/shaders/kawase_blur.wgsl` (58 LOC)
```wgsl
// L3
struct KawaseUniforms {
  texel_size: vec2<f32>,
  offset: f32,
  _pad: f32,
}
// L16
struct VsOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
}
// L21
@vertex fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> VsOut
// L22
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> VsOut
// L34
@fragment fn fs_downsample(in: VsOut) -> @location(0) vec4<f32>
// L35
fn fs_downsample(in: VsOut) -> @location(0) vec4<f32>
// L45
@fragment fn fs_upsample(in: VsOut) -> @location(0) vec4<f32>
// L46
fn fs_upsample(in: VsOut) -> @location(0) vec4<f32>
```

### `crates/halcyon-ui/src/shaders/liquid_frame.wgsl` (161 LOC)
```wgsl
// L6
struct LiquidRectUniform {
  center_half: vec4<f32>,
  radii: vec4<f32>,
  motion_props: vec4<f32>,
}
// L15
struct LiquidFrameUniforms {
  screen_size: vec2<f32>,
  smooth_factor: f32,
  rect_count: u32,
  surface_color: vec4<f32>,
  specular_color: vec4<f32>,
  frame_borders: vec4<f32>,
  frame_params: vec4<f32>,
  rects: array<LiquidRectUniform, 16>,
}
// L33
@vertex fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32>
// L34
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32>
// L43
fn sd_box(p: vec2<f32>, half_size: vec2<f32>) -> f32
// L48
fn sd_rounded_box4(p: vec2<f32>, half_size: vec2<f32>, r4: vec4<f32>) -> f32
// L57
fn smin_circular(a: f32, b: f32, k: f32) -> f32
// L65
fn smax_sharp_a(a: f32, b: f32, k: f32) -> f32
// L71
fn hash_noise(p: vec2<f32>) -> f32
// L76
@fragment fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32>
// L77
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32>
```
