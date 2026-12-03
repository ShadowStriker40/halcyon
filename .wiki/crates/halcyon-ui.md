---
title: "halcyon-ui API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-ui
files: 12
loc: 4548
---

# `halcyon-ui` — Public API & Symbol Card

> DX12 WGSL Liquid Quartz shaders (circular smin, Dual-Kawase blur, Bad Apple mask), interruptible spring physics, and SDF WM_NCHITTEST evaluator
> **Internal Dependencies:** [[halcyon-config]], [[halcyon-gpu]], [[halcyon-services]], [[halcyon-theme]]
> **External Dependencies:** `ab_glyph`, `bytemuck`, `serde`, `thiserror`, `tracing`, `wgpu`
> **Size:** 12 files, 4548 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-ui/src/bar.rs` (1365 LOC)
```rust
// L22
pub enum BarZone {
  Left,
  Center,
  Right,
  TrayOverflow,
  Off,
}
// L33
pub fn parse(raw: &str) -> Option<Self>
// L48
pub enum StatusIconKind {
  Network,
  Ethernet,
  Audio,
  Microphone,
  Bluetooth,
  Battery,
  PeripheralBattery,
  NightLight,
  LockStatus,
  Privacy,
  KbLayout,
  Notifications,
}
// L65
pub const ALL: &'static [Self] = &[
// L82
pub const fn slug(self) -> &'static str {
  match self {
  Self::Network => "network",
  Self::Ethernet => "ethernet",
  Self::Audio => "audio",
  Self::Microphone => "microphone",
  Self::Bluetooth => "bluetooth",
  Self::Battery => "battery",
  Self::PeripheralBattery => "peripheralBattery",
  Self::NightLight => "nightlight",
  Self::LockStatus => "lockStatus",
  Self::Privacy => "privacy",
  Self::KbLayout => "kbLayout",
  Self::Notifications => "notifications",
  }
}
// L101
pub fn from_prefixed(id: &str) -> Option<Self>
// L108
pub const fn icon(self) -> VectorIcon {
  match self {
  Self::Network => VectorIcon::Wifi,
  Self::Ethernet => VectorIcon::Ethernet,
  Self::Audio => VectorIcon::VolumeHigh,
  Self::Microphone => VectorIcon::Microphone,
  Self::Bluetooth => VectorIcon::Bluetooth,
  Self::Battery => VectorIcon::Battery,
  Self::PeripheralBattery => VectorIcon::PeripheralGamepad,
  Self::NightLight => VectorIcon::NightLight,
  Self::LockStatus => VectorIcon::Lock,
  Self::Privacy => VectorIcon::PrivacyShield,
  Self::KbLayout => VectorIcon::Shortcuts,
  Self::Notifications => VectorIcon::Bell,
  }
}
// L128
pub enum BarWidgetKind {
  Logo,
  Workspaces,
  AppMenu,
  LayoutToggle,
  Greeter,
  Dock,
  Tray,
  UpdateIndicator,
  Github,
  Media,
  Clock,
  StatusIcons,
  KbLayoutIndicator,
  NotificationsIndicator,
  PerfCpu,
  PerfMemory,
  PerfStorage,
  PerfNetwork,
  PerfGpu,
  PerfBattery,
  PeripheralBattery,
  GpuModePill,
  Performance,
  Weather,
  // ... }
// L166
pub const BUILTIN_IDS: &'static [&'static str] = &[
// L201
pub fn from_id(id: &str) -> Self
// L245
pub fn default_zone(&self) -> BarZone
// L258
pub fn opens_popout_on_hover(&self) -> bool
// L264
pub fn is_individually_draggable(&self) -> bool
// L271
pub struct BarTelemetryContext {
  pub active_workspace: u8,
  pub workspace_count: u8,
  pub occupied_workspaces: u16,
  pub layout_mode: WindowLayoutMode,
  pub focused_app_title: String,
  pub user_greeting: String,
  pub clock_primary: String,
  pub clock_secondary: String,
  pub kb_layout: String,
  pub caps_lock: bool,
  pub num_lock: bool,
  pub unread_notifications: u32,
  pub dnd_active: bool,
  pub keep_awake_active: bool,
  pub update_available: bool,
  pub github_notifications: u32,
  pub weather_temp_label: String,
  pub notes_count: u32,
  pub peripheral_battery_percent: Option<u8>,
  pub power_source: PowerSource,
  pub effective_gpu_mode: EffectiveRenderMode,
  pub telemetry: TelemetrySnapshot,
  pub media: Option<MediaSessionSnapshot>,
}
// L329
pub enum PowerAction {
  Lock,
  Sleep,
  Restart,
  Shutdown,
  PanicRestore,
}
// L339
pub enum BarAction {
  ToggleLauncher,
  SwitchWorkspace(u8),
  CycleWindowLayout,
  CycleGpuMode,
  ToggleKeepAwake,
  ToggleSidebar,
  TriggerScreenCapture,
  MinimizeAllDesktop,
  OpenPopout(String),
  ConfigMutated(BarConfig),
  RequestPowerAction(PowerAction),
}
// L355
pub struct LaidOutWidget {
  pub id: String,
  pub kind: BarWidgetKind,
  pub zone: BarZone,
  pub x: f32,
  pub y: f32,
  pub w: f32,
  pub h: f32,
}
// L368
pub fn contains(&self, px: f32, py: f32) -> bool
// L374
pub fn primary_center(&self, horizontal: bool) -> f32
// L385
pub struct BarLayoutGeometry {
  pub bar_rect: [f32; 4],
  pub horizontal: bool,
  pub widgets: Vec<LaidOutWidget>,
  pub popout_rect: Option<[f32; 4]>,
}
// L394
pub struct BarDragSession {
  pub widget_id: String,
  pub pointer_x: f32,
  pub pointer_y: f32,
  pub target_zone: BarZone,
  pub insert_before_id: Option<String>,
  pub indicator_rect: [f32; 4],
}
// L405
pub struct BarPopoutState {
  pub active_name: Option<String>,
  pub stays_open: bool,
  pub anchor_center: f32,
  pub close_deadline: Option<Instant>,
  pub open_spring: Spring1D,
}
// L427
pub struct BarState {
  pub edit_mode: bool,
  pub hovered_widget_id: Option<String>,
  pub overflow_widgets: Vec<String>,
  pub active_ws_spring: Spring1D,
  pub popout: BarPopoutState,
  pub drag: Option<BarDragSession>,
  pub layout: BarLayoutGeometry,
}
// L446
pub fn new() -> Self
// L459
pub fn tick(&mut self, dt_secs: f32, now: Instant, target_ws: u8) -> bool
// L477
pub fn recompute_layout( &mut self, screen_w: f32, screen_h: f32, config: &BarConfig, islands_mode: bool, dpi_scale: f32, ctx: &BarTelemetryContext,
// L663
pub fn handle_pointer_move(&mut self, px: f32, py: f32, now: Instant) -> bool
// L714
pub fn begin_drag(&mut self, px: f32, py: f32) -> bool
// L738
pub fn commit_drag(&mut self, config: &BarConfig) -> Option<BarAction>
// L762
pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<BarAction>
// L811
pub fn handle_wheel( &self, px: f32, py: f32, delta_y: f32, ctx: &BarTelemetryContext, ) -> Option<BarAction>
// L833
pub fn collect_liquid_rects(&self, islands_mode: bool, out: &mut Vec<HitRect>)
// L857
pub fn emit_draw_primitives( &self, draw: &mut UiDrawList, atlas: &mut GlyphAtlas, palette: &HalcyonPalette, budget: &RenderBudget, ctx: &BarTelemetryContext, dpi_scale: f32,
// L1161
pub fn move_widget_in_config( config: &mut BarConfig, widget_id: &str, target_zone: BarZone, before_id: Option<&str>, ) -> bool
```

### `crates/halcyon-ui/src/compositor.rs` (783 LOC)
```rust
// L27
pub enum CompositorError {
  SurfaceCreate(#[source] Box<wgpu::CreateSurfaceError>),
  DeviceRequest(#[source] Box<wgpu::RequestDeviceError>),
  NoSupportedFormat,
  SurfaceAcquire(#[from] wgpu::SurfaceError),
}
// L51
pub struct AssembledShellFrame {
  pub liquid_uniforms: LiquidFrameUniforms,
  pub hit_scene: LiquidHitScene,
  pub draw_list: UiDrawList,
}
// L60
pub fn build_shell_frame( screen_w: f32, screen_h: f32, dpi_scale: f32, config: &HalcyonConfig, palette: &HalcyonPalette, budget: &RenderBudget, bar: &BarState,
// L169
pub struct ShellCompositor {
  surface: wgpu::Surface<'static>,
  device: wgpu::Device,
  queue: wgpu::Queue,
  config: wgpu::SurfaceConfiguration,
  linear_sampler: wgpu::Sampler,
  kawase_down_pipeline: wgpu::RenderPipeline,
  kawase_up_pipeline: wgpu::RenderPipeline,
  kawase_bgl: wgpu::BindGroupLayout,
  kawase_uniform_buf: wgpu::Buffer,
  backdrop_source_tex: wgpu::Texture,
  backdrop_source_view: wgpu::TextureView,
  blur_half_tex: wgpu::Texture,
  blur_half_view: wgpu::TextureView,
  blur_quarter_tex: wgpu::Texture,
  blur_quarter_view: wgpu::TextureView,
  liquid_pipeline: wgpu::RenderPipeline,
  liquid_bgl: wgpu::BindGroupLayout,
  liquid_uniform_buf: wgpu::Buffer,
  ui_pipeline: wgpu::RenderPipeline,
  ui_bind_group: wgpu::BindGroup,
  ui_screen_buf: wgpu::Buffer,
  ui_instance_buf: wgpu::Buffer,
  ui_instance_capacity: usize,
  atlas_tex: wgpu::Texture,
  // ... }
// L205
pub async fn new( instance: &wgpu::Instance, adapter: wgpu::Adapter, target: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32, ) -> Result<Self, CompositorError>
// L467
pub fn resize(&mut self, width: u32, height: u32)
// L490
pub fn sync_glyph_atlas(&self, atlas: &mut GlyphAtlas)
// L518
pub fn render_frame( &mut self, assembled: &AssembledShellFrame, atlas: &mut GlyphAtlas, budget: &RenderBudget, ) -> Result<(), CompositorError>
```

### `crates/halcyon-ui/src/dock.rs` (640 LOC)
```rust
// L20
pub struct DockWindowSnapshot {
  pub hwnd_id: usize,
  pub title: String,
  pub app_id: String,
  pub rect_px: [i32; 4],
  pub is_focused: bool,
  pub is_minimized: bool,
}
// L32
pub struct DockItemState {
  pub app_id: String,
  pub label: String,
  pub pinned: bool,
  pub window_ids: Vec<usize>,
  pub is_focused: bool,
  pub all_minimized: bool,
  pub scale_spring: Spring1D,
  pub rect: [f32; 4],
}
// L45
pub enum DockAction {
  ToggleLauncher,
  ActivateWindow(usize),
  LaunchPinnedApp(String),
}
// L53
pub struct DockState {
  pub items: Vec<DockItemState>,
  pub show_launcher_icon: bool,
  pub fixed_length_percent: Option<f32>,
  pub reveal_delay_ms: u64,
  pub scroll_offset: f32,
  pub max_scroll: f32,
  pub reveal_spring: Spring1D,
  pub dodging: bool,
  pub pointer_in_reach: bool,
  pub pointer_over_dock: bool,
  pub reveal_active: bool,
  pub hovered_index: Option<usize>,
  pub pointer_pos: Option<(f32, f32)>,
  pub dock_rect: [f32; 4],
  pub launcher_rect: Option<[f32; 4]>,
  reveal_deadline: Option<Instant>,
  unhover_deadline: Option<Instant>,
}
// L82
pub fn new() -> Self
// L105
pub fn sync_windows(&mut self, config: &DockConfig, windows: &[DockWindowSnapshot])
// L188
pub fn tick( &mut self, dt_secs: f32, now: Instant, screen_w: f32, screen_h: f32, dpi_scale: f32, config: &DockConfig,
// L366
pub fn handle_pointer_move( &mut self, px: f32, py: f32, screen_w: f32, screen_h: f32, config: &DockConfig, now: Instant,
// L417
pub fn handle_wheel(&mut self, px: f32, py: f32, delta_y: f32, config: &DockConfig) -> bool
// L432
pub fn handle_left_click(&self, px: f32, py: f32) -> Option<DockAction>
// L452
pub fn collect_liquid_rect(&self, config: &DockConfig, out: &mut Vec<HitRect>)
// L471
pub fn emit_draw_primitives( &self, draw: &mut UiDrawList, atlas: &mut GlyphAtlas, palette: &HalcyonPalette, budget: &RenderBudget, config: &DockConfig, dpi_scale: f32,
// L589
pub fn compute_raised_cosine_magnification( cursor_pos: f32, item_start: f32, item_end: f32, item_size: f32, spacing: f32, max_magnification: f32, ) -> f32
```

### `crates/halcyon-ui/src/glyph_atlas.rs` (697 LOC)
```rust
// L17
pub const ATLAS_DIM: u32 = 1024;
// L21
pub enum FontFace {
  DisplaySans,
  MonoTabular,
}
// L28
pub enum VectorIcon {
  HalcyonLogo,
  Wifi,
  Ethernet,
  VolumeHigh,
  VolumeMuted,
  Microphone,
  Bluetooth,
  Battery,
  BatteryCharging,
  PeripheralGamepad,
  NightLight,
  Lock,
  PrivacyShield,
  Bell,
  BellDnd,
  Cpu,
  Memory,
  Storage,
  Network,
  Gpu,
  WeatherSun,
  WeatherCloud,
  Notes,
  Shortcuts,
  // ... }
// L65
pub const ALL: &'static [Self] = &[
// L103
pub struct CachedGlyph {
  pub uv_rect: [f32; 4],
  pub offset_x: f32,
  pub offset_y: f32,
  pub width: f32,
  pub height: f32,
  pub advance_x: f32,
}
// L120
pub struct GlyphAtlas {
  width: u32,
  height: u32,
  pixels: Vec<u8>,
  shelf_x: u32,
  shelf_y: u32,
  shelf_h: u32,
  dirty: bool,
  sans_font: Option<FontArc>,
  mono_font: Option<FontArc>,
  glyphs: HashMap<GlyphKey, CachedGlyph>,
  icons: HashMap<VectorIcon, [f32; 4]>,
}
// L143
pub fn new() -> Self
// L162
pub fn load_bundled_fonts(&mut self, fonts_dir: &Path)
// L192
pub fn load_font_bytes(&mut self, face: FontFace, bytes: Vec<u8>) -> bool
// L206
pub fn has_font(&self, face: FontFace) -> bool
// L215
pub const fn dimensions(&self) -> (u32, u32) {
  (self.width, self.height)
}
// L221
pub fn pixels(&self) -> &[u8]
// L227
pub const fn is_dirty(&self) -> bool {
  self.dirty
}
// L232
pub fn clear_dirty(&mut self)
// L238
pub fn icon_uv(&self, icon: VectorIcon) -> [f32; 4]
// L243
pub fn measure_text(&mut self, face: FontFace, text: &str, px_size: f32) -> (f32, f32)
// L254
pub fn push_text( &mut self, draw: &mut UiDrawList, face: FontFace, text: &str, origin_x: f32, top_y: f32, px_size: f32,
// L284
pub fn push_icon( &self, draw: &mut UiDrawList, icon: VectorIcon, x: f32, y: f32, size: f32, color: [f32; 4],
```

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

### `crates/halcyon-ui/src/lib.rs` (319 LOC)
```rust
// L7
pub mod bar;
// L8
pub mod compositor;
// L9
pub mod dock;
// L10
pub mod glyph_atlas;
// L11
pub mod hit_test;
// L12
pub mod primitives;
// L13
pub mod spring;
// L31
pub const LIQUID_FRAME_WGSL: &str = include_str!("shaders/liquid_frame.wgsl");
// L34
pub const KAWASE_BLUR_WGSL: &str = include_str!("shaders/kawase_blur.wgsl");
// L37
pub const BADAPPLE_MASK_WGSL: &str = include_str!("shaders/badapple_mask.wgsl");
// L40
pub const UI_PRIMITIVES_WGSL: &str = include_str!("shaders/ui_primitives.wgsl");
// L45
pub struct LiquidRectUniform {
  pub center_half: [f32; 4],
  pub radii: [f32; 4],
  pub motion_props: [f32; 4],
}
// L54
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

### `crates/halcyon-ui/src/primitives.rs` (160 LOC)
```rust
// L8
pub struct UiScreenUniforms {
  pub screen_size: [f32; 2],
  pub _pad: [f32; 2],
}
// L16
pub struct UiInstanceRaw {
  pub rect_xywh: [f32; 4],
  pub uv_xywh: [f32; 4],
  pub fill_color: [f32; 4],
  pub border_color: [f32; 4],
  pub params: [f32; 4],
}
// L32
pub const fn vertex_buffer_layout() -> wgpu::VertexBufferLayout<'static> {
  const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
  0 => Float32x4,
  1 => Float32x4,
  2 => Float32x4,
  3 => Float32x4,
  4 => Float32x4,
  ];
  wgpu::VertexBufferLayout {
  array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
  step_mode: wgpu::VertexStepMode::Instance,
  attributes: &ATTRS,
  }
}
// L50
pub struct UiDrawList {
  instances: Vec<UiInstanceRaw>,
}
// L57
pub fn with_capacity(cap: usize) -> Self
// L64
pub fn clear(&mut self)
// L70
pub fn as_slice(&self) -> &[UiInstanceRaw]
// L76
pub fn len(&self) -> usize
// L82
pub fn is_empty(&self) -> bool
// L88
pub fn push_rounded_rect( &mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, fill_color: [f32; 4],
// L114
pub fn push_ring_gauge( &mut self, x: f32, y: f32, size: f32, thickness: f32, progress: f32, active_color: [f32; 4],
// L139
pub fn push_atlas_quad( &mut self, x: f32, y: f32, w: f32, h: f32, uv_rect: [f32; 4],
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

### `crates/halcyon-ui/src/shaders/liquid_frame.wgsl` (171 LOC)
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
// L37
@vertex fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32>
// L38
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32>
// L47
fn sd_box(p: vec2<f32>, half_size: vec2<f32>) -> f32
// L52
fn sd_rounded_box4(p: vec2<f32>, half_size: vec2<f32>, r4: vec4<f32>) -> f32
// L61
fn smin_circular(a: f32, b: f32, k: f32) -> f32
// L69
fn smax_sharp_a(a: f32, b: f32, k: f32) -> f32
// L75
fn hash_noise(p: vec2<f32>) -> f32
// L80
@fragment fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32>
// L81
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32>
```

### `crates/halcyon-ui/src/shaders/ui_primitives.wgsl` (143 LOC)
```wgsl
// L4
struct UiScreenUniforms {
  screen_size: vec2<f32>,
  _pad: vec2<f32>,
}
// L16
struct InstanceIn {
  @location(0) rect_xywh: vec4<f32>,
  @location(1) uv_xywh: vec4<f32>,
  @location(2) fill_color: vec4<f32>,
  @location(3) border_color: vec4<f32>,
  @location(4) params: vec4<f32>,
}
// L25
struct VsOut {
  @builtin(position) clip_pos: vec4<f32>,
  @location(0) local_px: vec2<f32>,
  @location(1) half_size: vec2<f32>,
  @location(2) uv: vec2<f32>,
  @location(3) fill_color: vec4<f32>,
  @location(4) border_color: vec4<f32>,
  @location(5) params: vec4<f32>,
  @location(6) ring_data: vec4<f32>,
}
// L36
@vertex fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut
// L37
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut
// L67
fn sd_rounded_rect(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32
// L73
@fragment fn fs_main(in: VsOut) -> @location(0) vec4<f32>
// L74
fn fs_main(in: VsOut) -> @location(0) vec4<f32>
```
