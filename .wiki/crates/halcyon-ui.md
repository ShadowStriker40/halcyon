---
title: "halcyon-ui API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-ui
files: 15
loc: 8398
---

# `halcyon-ui` — Public API & Symbol Card

> DX12 WGSL Liquid Quartz shaders (circular smin, Dual-Kawase blur, Bad Apple mask), interruptible spring physics, and SDF WM_NCHITTEST evaluator
> **Internal Dependencies:** [[halcyon-audio]], [[halcyon-config]], [[halcyon-gpu]], [[halcyon-services]], [[halcyon-theme]]
> **External Dependencies:** `ab_glyph`, `bytemuck`, `chrono`, `serde`, `thiserror`, `tracing`, `wgpu`
> **Size:** 15 files, 8398 LOC | Back to [[CODE_GRAPH]] & [[index]]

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

### `crates/halcyon-ui/src/compositor.rs` (887 LOC)
```rust
// L30
pub enum CompositorError {
  SurfaceCreate(#[source] Box<wgpu::CreateSurfaceError>),
  DeviceRequest(#[source] Box<wgpu::RequestDeviceError>),
  NoSupportedFormat,
  SurfaceAcquire(#[from] wgpu::SurfaceError),
}
// L54
pub struct AssembledShellFrame {
  pub liquid_uniforms: LiquidFrameUniforms,
  pub hit_scene: LiquidHitScene,
  pub draw_list: UiDrawList,
}
// L61
pub struct ShellDrawersFrame<'a> {
  pub launcher: &'a LauncherState,
  pub dashboard: &'a mut DashboardState,
  pub dashboard_data: &'a DashboardDataContext<'a>,
  pub osd: &'a OsdState,
}
// L71
pub fn build_shell_frame( screen_w: f32, screen_h: f32, dpi_scale: f32, config: &HalcyonConfig, palette: &HalcyonPalette, budget: &RenderBudget, bar: &BarState,
// L101
pub fn build_shell_frame_with_drawers( screen_w: f32, screen_h: f32, dpi_scale: f32, config: &HalcyonConfig, palette: &HalcyonPalette, budget: &RenderBudget, bar: &BarState,
// L273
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
// L309
pub async fn new( instance: &wgpu::Instance, adapter: wgpu::Adapter, target: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32, ) -> Result<Self, CompositorError>
// L571
pub fn resize(&mut self, width: u32, height: u32)
// L594
pub fn sync_glyph_atlas(&self, atlas: &mut GlyphAtlas)
// L622
pub fn render_frame( &mut self, assembled: &AssembledShellFrame, atlas: &mut GlyphAtlas, budget: &RenderBudget, ) -> Result<(), CompositorError>
```

### `crates/halcyon-ui/src/dashboard.rs` (1510 LOC)
```rust
// L26
pub enum DashboardTab {
  Dash,
  Media,
  Performance,
  Weather,
  Notes,
  Wallhaven,
  Terminal,
}
// L39
pub const fn label(self) -> &'static str {
  match self {
  Self::Dash => "Dash",
  Self::Media => "Media",
  Self::Performance => "Perf",
  Self::Weather => "Weather",
  Self::Notes => "Notes",
  Self::Wallhaven => "Wallhaven",
  Self::Terminal => "Terminal",
  }
}
// L53
pub const fn icon(self) -> VectorIcon {
  match self {
  Self::Dash => VectorIcon::Calendar,
  Self::Media => VectorIcon::MediaPlay,
  Self::Performance => VectorIcon::Cpu,
  Self::Weather => VectorIcon::WeatherSun,
  Self::Notes => VectorIcon::Notes,
  Self::Wallhaven => VectorIcon::Wallpaper,
  Self::Terminal => VectorIcon::Terminal,
  }
}
// L67
pub fn parse(raw: &str) -> Self
// L82
pub struct TelemetryHistory {
  capacity: usize,
  pub cpu: VecDeque<f32>,
  pub ram: VecDeque<f32>,
  pub disk: VecDeque<f32>,
  pub net_rx_norm: VecDeque<f32>,
  pub net_tx_norm: VecDeque<f32>,
  peak_net_bps: f32,
}
// L101
pub fn new(capacity: usize) -> Self
// L115
pub fn push(&mut self, snap: &TelemetrySnapshot)
// L148
pub struct DashboardTerminalRow {
  pub spans: Vec<(String, Option<u8>)>,
}
// L153
pub struct DashboardDataContext<'a> {
  pub user_name: &'a str,
  pub clock_primary: &'a str,
  pub clock_date: &'a str,
  pub telemetry: &'a TelemetrySnapshot,
  pub history: &'a TelemetryHistory,
  pub power_source: PowerSource,
  pub gpu_mode: EffectiveRenderMode,
  pub gpu_adapter_name: &'a str,
  pub media: Option<&'a MediaSessionSnapshot>,
  pub spectrum: &'a SpectrumFrame,
  pub lyrics: &'a [SyncedLyricLine],
  pub weather: &'a WeatherForecastSnapshot,
  pub notes: &'a [NoteDocument],
  pub active_note_index: usize,
  pub wallhaven_entries: &'a [WallhavenWallpaperEntry],
  pub terminal_rows: &'a [DashboardTerminalRow],
  pub terminal_alive: bool,
}
// L175
pub enum DashboardAction {
  MediaPlayPause,
  MediaNext,
  MediaPrevious,
  RefreshWeather,
  NoteSelect(usize),
  NoteCreate,
  NoteDeleteActive,
  NoteTypeChar(char),
  NoteNewline,
  NoteBackspace,
  WallhavenSearch {
  query: String,
  category: WallhavenCategoryFilter,
  },
  WallhavenDownloadApply(usize),
  TerminalSendInput(String),
  TerminalSendCtrlC,
  TerminalClear,
  TerminalRestart,
  Close,
}
// L212
pub struct DashboardState {
  pub open: bool,
  pub active_tab: DashboardTab,
  pub calendar_year: i32,
  pub calendar_month: u32,
  pub wallhaven_query: String,
  pub wallhaven_category: WallhavenCategoryFilter,
  pub terminal_input_line: String,
  pub open_spring: Spring1D,
  pub tab_indicator_x: Spring1D,
  pub tab_indicator_w: Spring1D,
  pub drawer_rect: [f32; 4],
  tab_hits: Vec<TabHit>,
  click_regions: Vec<ClickRegion>,
  cal_prev_rect: [f32; 4],
  cal_next_rect: [f32; 4],
  wh_chip_rects: Vec<(WallhavenCategoryFilter, [f32; 4])>,
}
// L240
pub fn new() -> Self
// L264
pub const fn is_open(&self) -> bool {
  self.open
}
// L270
pub fn is_rendered(&self) -> bool
// L276
pub const fn wants_keyboard(&self) -> bool {
  self.open
  && matches!(
  self.active_tab,
  DashboardTab::Notes | DashboardTab::Wallhaven | DashboardTab::Terminal
  )
}
// L286
pub fn shows_live_visualizer(&self) -> bool
// L291
pub fn toggle(&mut self)
// L298
pub fn open_tab(&mut self, tab: DashboardTab)
// L305
pub fn close(&mut self)
// L312
pub fn visible_tabs(config: &DashboardConfig) -> Vec<DashboardTab>
// L331
pub fn tick( &mut self, dt_secs: f32, screen_w: f32, screen_h: f32, dpi_scale: f32, config: &DashboardConfig, frame_border_px: f32,
// L380
pub fn handle_text_char(&mut self, ch: char) -> Option<DashboardAction>
// L399
pub fn handle_key_down(&mut self, vk: u16, ctrl: bool) -> Option<DashboardAction>
// L445
pub fn handle_wheel( &mut self, px: f32, py: f32, delta_y: f32, config: &DashboardConfig, ) -> bool
// L474
pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<DashboardAction>
// L530
pub fn contains_point(&self, px: f32, py: f32) -> bool
// L535
pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>)
// L554
pub fn emit_draw_primitives( &mut self, draw: &mut UiDrawList, atlas: &mut GlyphAtlas, palette: &HalcyonPalette, budget: &RenderBudget, config: &DashboardConfig, data: &DashboardDataContext<'_>,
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

### `crates/halcyon-ui/src/glyph_atlas.rs` (857 LOC)
```rust
// L17
pub const ATLAS_DIM: u32 = 2048;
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
// L83
pub const ALL: &'static [Self] = &[
// L139
pub struct CachedGlyph {
  pub uv_rect: [f32; 4],
  pub offset_x: f32,
  pub offset_y: f32,
  pub width: f32,
  pub height: f32,
  pub advance_x: f32,
}
// L156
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
// L179
pub fn new() -> Self
// L198
pub fn load_bundled_fonts(&mut self, fonts_dir: &Path)
// L228
pub fn load_font_bytes(&mut self, face: FontFace, bytes: Vec<u8>) -> bool
// L242
pub fn has_font(&self, face: FontFace) -> bool
// L251
pub const fn dimensions(&self) -> (u32, u32) {
  (self.width, self.height)
}
// L257
pub fn pixels(&self) -> &[u8]
// L263
pub const fn is_dirty(&self) -> bool {
  self.dirty
}
// L268
pub fn clear_dirty(&mut self)
// L274
pub fn icon_uv(&self, icon: VectorIcon) -> [f32; 4]
// L279
pub fn measure_text(&mut self, face: FontFace, text: &str, px_size: f32) -> (f32, f32)
// L290
pub fn push_text( &mut self, draw: &mut UiDrawList, face: FontFace, text: &str, origin_x: f32, top_y: f32, px_size: f32,
// L320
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

### `crates/halcyon-ui/src/launcher.rs` (1297 LOC)
```rust
// L25
pub enum LauncherMode {
  Unified,
  Commands,
  Calculator,
  Clipboard,
  Emoji,
  Wallpapers,
  Windows,
}
// L38
pub const fn label(self) -> &'static str {
  match self {
  Self::Unified => "Apps",
  Self::Commands => "Commands",
  Self::Calculator => "Math",
  Self::Clipboard => "Clipboard",
  Self::Emoji => "Symbols",
  Self::Wallpapers => "Wallpapers",
  Self::Windows => "Windows",
  }
}
// L52
pub const fn icon(self) -> VectorIcon {
  match self {
  Self::Unified => VectorIcon::Search,
  Self::Commands => VectorIcon::Terminal,
  Self::Calculator => VectorIcon::Calculator,
  Self::Clipboard => VectorIcon::Clipboard,
  Self::Emoji => VectorIcon::Sparkles,
  Self::Wallpapers => VectorIcon::Wallpaper,
  Self::Windows => VectorIcon::LayoutFloating,
  }
}
// L67
pub struct LauncherAppItem {
  pub id: String,
  pub name: String,
  pub category: String,
  pub target: String,
  pub pinned: bool,
}
// L77
pub struct LauncherClipboardItem {
  pub id: u64,
  pub preview: String,
  pub full_text: String,
  pub char_count: usize,
  pub pinned: bool,
}
// L87
pub struct WallpaperCandidate {
  pub name: String,
  pub category: String,
  pub path: Option<PathBuf>,
  pub scheme_slug: Option<String>,
  pub is_animated: bool,
  pub swatches: [[f32; 4]; 3],
}
// L99
pub enum LauncherShellCommand {
  OpenDashboard,
  OpenTerminalTab,
  CycleGpuMode,
  CycleWindowLayout,
  ToggleKeepAwake,
  ToggleDarkMode,
  CycleOsdStyle,
  CycleWallpaperLayout,
  ReloadConfig,
  PanicRestore,
}
// L114
pub enum LauncherAction {
  LaunchAppTarget(String),
  ActivateWindow(usize),
  CopyToClipboard(String),
  ApplyWallpaper {
  path: Option<PathBuf>,
  scheme_slug: Option<String>,
  },
  SetWallpaperLayout(WallpaperSwitcherLayout),
  SetOsdStyle(OsdStyle),
  RunShellCommand(LauncherShellCommand),
  Close,
}
// L152
pub struct LauncherDataContext<'a> {
  pub apps: &'a [LauncherAppItem],
  pub clipboard: &'a [LauncherClipboardItem],
  pub wallpapers: &'a [WallpaperCandidate],
  pub windows: &'a [DockWindowSnapshot],
}
// L161
pub struct LauncherState {
  pub open: bool,
  pub detached: bool,
  pub mode: LauncherMode,
  pub query: String,
  pub selected_index: usize,
  pub wallpaper_filter: String,
  pub open_spring: Spring1D,
  pub drawer_rect: [f32; 4],
  last_opened_at: Option<Instant>,
  cached_rows: Vec<RenderedResultRow>,
  cached_mode_pills: Vec<ModePillRect>,
  cached_wp_layout_btns: Vec<LayoutButtonRect>,
  cached_math: Option<MathEvalResult>,
}
// L186
pub fn new() -> Self
// L206
pub const fn is_open(&self) -> bool {
  self.open
}
// L212
pub fn is_rendered(&self) -> bool
// L218
pub fn open_mode(&mut self, mode: LauncherMode, now: Instant)
// L236
pub fn toggle_or_dedup_open(&mut self, mode: LauncherMode, now: Instant)
// L255
pub fn close(&mut self)
// L261
pub fn push_char(&mut self, ch: char)
// L271
pub fn handle_key_down( &mut self, vk: u16, ctrl: bool, clipboard_top: Option<&str>, ) -> Option<LauncherAction>
// L381
pub fn tick_and_layout( &mut self, dt_secs: f32, screen_w: f32, screen_h: f32, dpi_scale: f32, config: &LauncherConfig, frame_border_px: f32,
// L858
pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool
// L876
pub fn handle_wheel(&mut self, px: f32, py: f32, delta_y: f32) -> bool
// L889
pub fn handle_left_click(&mut self, px: f32, py: f32, now: Instant) -> Option<LauncherAction>
// L928
pub fn contains_point(&self, px: f32, py: f32) -> bool
// L934
pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>)
// L958
pub fn emit_draw_primitives( &self, draw: &mut UiDrawList, atlas: &mut GlyphAtlas, palette: &HalcyonPalette, budget: &RenderBudget, config: &LauncherConfig, dpi_scale: f32,
```

### `crates/halcyon-ui/src/lib.rs` (334 LOC)
```rust
// L7
pub mod bar;
// L8
pub mod compositor;
// L9
pub mod dashboard;
// L10
pub mod dock;
// L11
pub mod glyph_atlas;
// L12
pub mod hit_test;
// L13
pub mod launcher;
// L14
pub mod osd;
// L15
pub mod primitives;
// L16
pub mod spring;
// L46
pub const LIQUID_FRAME_WGSL: &str = include_str!("shaders/liquid_frame.wgsl");
// L49
pub const KAWASE_BLUR_WGSL: &str = include_str!("shaders/kawase_blur.wgsl");
// L52
pub const BADAPPLE_MASK_WGSL: &str = include_str!("shaders/badapple_mask.wgsl");
// L55
pub const UI_PRIMITIVES_WGSL: &str = include_str!("shaders/ui_primitives.wgsl");
// L60
pub struct LiquidRectUniform {
  pub center_half: [f32; 4],
  pub radii: [f32; 4],
  pub motion_props: [f32; 4],
}
// L69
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

### `crates/halcyon-ui/src/osd.rs` (687 LOC)
```rust
// L20
pub enum OsdChannel {
  MasterVolume,
  Microphone,
  Brightness,
  CapsLock,
  GpuMode,
  LayoutMode,
}
// L31
pub enum OsdAction {
  AdjustVolume(f32),
  ToggleVolumeMute,
  AdjustBrightness(f32),
  ToggleMicMute,
}
// L40
pub struct OsdState {
  pub channel: OsdChannel,
  pub value: f32,
  pub muted: bool,
  pub title: String,
  pub subtitle: String,
  pub visible: bool,
  pub hovered: bool,
  pub reveal_spring: Spring1D,
  pub value_spring: Spring1D,
  pub osd_rect: [f32; 4],
  hide_deadline: Option<Instant>,
}
// L63
pub fn new() -> Self
// L81
pub fn trigger( &mut self, channel: OsdChannel, value: f32, muted: bool, title: impl Into<String>, subtitle: impl Into<String>, config: &OsdConfig,
// L108
pub fn is_rendered(&self) -> bool
// L114
pub fn tick( &mut self, dt_secs: f32, now: Instant, screen_w: f32, screen_h: f32, dpi_scale: f32, config: &OsdConfig,
// L200
pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool
// L215
pub fn handle_wheel(&self, px: f32, py: f32, delta_y: f32) -> Option<OsdAction>
// L233
pub fn handle_left_click(&self, px: f32, py: f32) -> Option<OsdAction>
// L249
pub fn collect_liquid_rect( &self, config: &OsdConfig, bar_edge: ScreenEdge, dpi_scale: f32, out: &mut Vec<HitRect>, )
// L290
pub fn emit_draw_primitives( &self, draw: &mut UiDrawList, atlas: &mut GlyphAtlas, palette: &HalcyonPalette, budget: &RenderBudget, config: &OsdConfig, dpi_scale: f32,
```

### `crates/halcyon-ui/src/primitives.rs` (237 LOC)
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
// L162
pub fn push_progress_bar( &mut self, x: f32, y: f32, w: f32, h: f32, value: f32, vertical: bool,
// L189
pub fn push_sparkline( &mut self, rect: [f32; 4],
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
