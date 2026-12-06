---
title: "halcyon-config API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-config
files: 8
loc: 1611
---

# `halcyon-config` — Public API & Symbol Card

> 24-domain typed configuration, motion profiles, GPU/power policy, quarantine recovery, and live file watching for Halcyon
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `chrono`, `dirs`, `notify`, `serde`, `serde_json`, `tempfile`, `thiserror`, `toml`, `tracing`
> **Size:** 8 files, 1611 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-config/src/error.rs` (45 LOC)
```rust
// L8
pub enum ConfigError {
  PathResolution(String),
  Io {
  path: PathBuf,
  source: std::io::Error,
  },
  TomlParse {
  path: PathBuf,
  source: Box<toml::de::Error>,
  },
  TomlSerialize(#[from] toml::ser::Error),
  MotionJson {
  path: PathBuf,
  source: serde_json::Error,
  },
  Watcher(#[from] notify::Error),
}
```

### `crates/halcyon-config/src/gpu_profile.rs` (121 LOC)
```rust
// L8
pub enum GpuMode {
  AutoHybrid,
  DedicatedGpu,
  IntegratedGpu,
  SplitHybrid,
  LowEndFeatherweight,
}
// L26
pub struct GamingModePolicy {
  pub auto_detect_fullscreen_games: bool,
  pub manual_enabled: bool,
  pub pause_wallpapers: bool,
  pub pause_visualizers: bool,
  pub suppress_notifications: bool,
  pub hide_shell_over_fullscreen: bool,
  pub explicit_game_processes: Vec<String>,
}
// L60
pub struct DcBatteryPolicy {
  pub auto_throttle_on_dc: bool,
  pub prevent_dgpu_wakeup: bool,
  pub max_blur_passes_on_dc: u8,
  pub visualizer_fps_cap_on_dc: u32,
  pub pause_video_wallpapers_on_dc: bool,
  pub critical_battery_percent: u8,
}
// L91
pub struct GpuPowerConfig {
  pub mode: GpuMode,
  pub idle_zero_fps_pacing: bool,
  pub max_fps_cap: u32,
  pub ac_blur_passes: u8,
  pub preferred_adapter_substring: Option<String>,
  pub gaming: GamingModePolicy,
  pub battery: DcBatteryPolicy,
}
```

### `crates/halcyon-config/src/lib.rs` (111 LOC)
```rust
// L6
pub mod error;
// L7
pub mod gpu_profile;
// L8
pub mod motion;
// L9
pub mod paths;
// L10
pub mod quarantine;
// L11
pub mod schema;
// L12
pub mod store;
```

### `crates/halcyon-config/src/motion.rs` (244 LOC)
```rust
// L12
pub enum MotionPreset {
  ButterySilk,
  SnappyTactile,
  SpringBouncy,
  CinematicGlider,
  Custom,
}
// L27
pub type ExpressiveCurve = [f32; 6];
// L32
pub struct MotionCurves {
  pub expressive_default_spatial: ExpressiveCurve,
  pub expressive_fast_spatial: ExpressiveCurve,
  pub expressive_slow_spatial: ExpressiveCurve,
  pub expressive_default_effects: ExpressiveCurve,
  pub expressive_fast_effects: ExpressiveCurve,
  pub expressive_slow_effects: ExpressiveCurve,
}
// L44
pub struct MotionDurations {
  pub expressive_default_spatial: u32,
  pub expressive_fast_spatial: u32,
  pub expressive_slow_spatial: u32,
  pub expressive_default_effects: u32,
  pub expressive_fast_effects: u32,
  pub expressive_slow_effects: u32,
}
// L55
pub struct MotionProfile {
  pub name: String,
  pub description: String,
  pub curves: MotionCurves,
  pub durations: MotionDurations,
}
// L79
pub fn from_preset(preset: MotionPreset) -> Self
// L165
pub fn load_json(path: &Path) -> Result<Self, ConfigError>
// L187
pub fn sample_cubic_bezier(curve: ExpressiveCurve, t: f32) -> f32
```

### `crates/halcyon-config/src/paths.rs` (105 LOC)
```rust
// L8
pub const PORTABLE_FLAG_FILENAME: &str = "portable.flag";
// L12
pub struct HalcyonPaths {
  pub portable: bool,
  pub config_dir: PathBuf,
  pub state_dir: PathBuf,
  pub cache_dir: PathBuf,
  pub plugins_dir: PathBuf,
  pub config_file: PathBuf,
  pub restore_journal_file: PathBuf,
}
// L33
pub fn discover(exe_dir: Option<&Path>) -> Result<Self, ConfigError>
// L44
pub fn portable_in(root_dir: &Path) -> Self
// L64
pub fn installed_default() -> Result<Self, ConfigError>
// L90
pub fn ensure_dirs(&self) -> Result<(), ConfigError>
```

### `crates/halcyon-config/src/quarantine.rs` (42 LOC)
```rust
// L11
pub struct QuarantineRecord {
  pub original_path: PathBuf,
  pub quarantined_path: PathBuf,
  pub reason: String,
}
// L19
pub fn quarantine_corrupt_file( config_path: &Path, reason: impl Into<String>, ) -> Result<QuarantineRecord, ConfigError>
```

### `crates/halcyon-config/src/schema.rs` (763 LOC)
```rust
// L15
pub struct HalcyonConfig {
  pub schema_version: u32,
  pub general: GeneralConfig,
  pub gpu_power: GpuPowerConfig,
  pub appearance: AppearanceConfig,
  pub motion: MotionConfig,
  pub frame: FrameConfig,
  pub bar: BarConfig,
  pub dock: DockConfig,
  pub launcher: LauncherConfig,
  pub dashboard: DashboardConfig,
  pub sidebar: SidebarConfig,
  pub ai: AiConfig,
  pub notifications: NotificationsConfig,
  pub osd: OsdConfig,
  pub overview: OverviewConfig,
  pub window_manager: WindowManagerConfig,
  pub background: BackgroundConfig,
  pub lock_screen: LockScreenConfig,
  pub utilities: UtilitiesConfig,
  pub shortcuts: ShortcutsConfig,
  pub touchpad: TouchpadGesturesConfig,
  pub audio: AudioConfig,
  pub plugins: PluginsConfig,
  pub studio: StudioConfig,
  // ... }
// L78
pub enum ShellTakeoverMode {
  DeepCloak,
  PureShell,
}
// L89
pub struct GeneralConfig {
  pub master_enabled: bool,
  pub takeover_mode: ShellTakeoverMode,
  pub high_priority_boot: bool,
  pub start_on_windows_login: bool,
  pub check_github_updates: bool,
  pub language: String,
  pub debug_logging: bool,
  pub default_terminal: String,
  pub default_browser: String,
}
// L120
pub enum ScreenEdge {
  Left,
  Right,
  Top,
  Bottom,
}
// L131
pub struct AppearanceConfig {
  pub dark_mode: bool,
  pub adaptive_wallpaper_chroma: bool,
  pub active_scheme: String,
  pub islands_mode: bool,
  pub pitch_black_bezel: bool,
  pub surface_opacity: f32,
  pub specular_hairline_opacity: f32,
  pub optical_noise_intensity: f32,
  pub font_display: String,
  pub font_mono: String,
  pub font_scale: f32,
  pub corner_radius: f32,
  pub sync_dwm_window_borders: bool,
}
// L170
pub struct MotionConfig {
  pub preset: MotionPreset,
  pub speed_multiplier: f32,
  pub reduce_motion: bool,
  pub interruptible_springs: bool,
  pub spring_stiffness: f32,
  pub spring_damping: f32,
}
// L195
pub struct FrameConfig {
  pub enabled: bool,
  pub thickness_px: f32,
  pub inner_radius_px: f32,
  pub fillet_smooth_k: f32,
  pub reserve_workarea: bool,
}
// L218
pub struct BarConfig {
  pub enabled: bool,
  pub edge: ScreenEdge,
  pub thickness_px: f32,
  pub show_on_all_monitors: bool,
  pub drag_drop_edit_enabled: bool,
  pub left_widgets: Vec<String>,
  pub center_widgets: Vec<String>,
  pub right_widgets: Vec<String>,
}
// L259
pub struct DockConfig {
  pub enabled: bool,
  pub edge: ScreenEdge,
  pub detached_island: bool,
  pub intellihide: bool,
  pub icon_size_px: f32,
  pub magnification_scale: f32,
  pub pinned_apps: Vec<String>,
}
// L290
pub enum WallpaperSwitcherLayout {
  BottomStrip,
  SlantedCarousel3d,
  HexagonalHoneycomb,
}
// L300
pub struct LauncherConfig {
  pub fuzzy_matching: bool,
  pub enable_math_qalculator: bool,
  pub max_clipboard_entries: usize,
  pub wallpaper_layout: WallpaperSwitcherLayout,
  pub show_favorites_rail: bool,
  pub window_switcher_grid: bool,
}
// L325
pub struct DashboardConfig {
  pub enabled: bool,
  pub default_tab: String,
  pub enable_conpty_terminal: bool,
  pub enable_wallhaven_tab: bool,
  pub telemetry_poll_ms: u64,
  pub weather_city: String,
  pub use_celsius: bool,
}
// L352
pub struct SidebarConfig {
  pub enabled: bool,
  pub width_px: u32,
  pub enable_news_tab: bool,
  pub enable_dino_game: bool,
}
// L373
pub struct AiConfig {
  pub enabled: bool,
  pub provider: String,
  pub endpoint_url: String,
  pub model: String,
  pub allow_shell_tool_calls: bool,
}
// L396
pub struct NotificationsConfig {
  pub enabled: bool,
  pub toast_timeout_ms: u32,
  pub group_by_application: bool,
  pub user_dnd: bool,
  pub sound_file: String,
  pub muted_apps: Vec<String>,
}
// L421
pub enum OsdStyle {
  EdgeLiquid,
  Pill,
  Compact,
  Radial,
  FloatingCard,
  MinimalBar,
}
// L434
pub struct OsdConfig {
  pub enabled: bool,
  pub suppress_native_windows_osd: bool,
  pub style: OsdStyle,
  pub hide_delay_ms: u32,
}
// L455
pub struct OverviewConfig {
  pub enabled: bool,
  pub live_dwm_thumbnails: bool,
  pub show_window_inspector: bool,
  pub zoom_scale: f32,
}
// L476
pub enum WindowLayoutMode {
  Floating,
  Dwindle,
  MasterStack,
  Monocle,
}
// L487
pub struct WindowManagerConfig {
  pub default_layout: WindowLayoutMode,
  pub workspace_count: u8,
  pub inner_gap_px: f32,
  pub outer_gap_px: f32,
  pub ctrl_drag_tear_off_float: bool,
  pub snap_back_to_tile_on_edge_drop: bool,
  pub auto_float_dialogs_and_games: bool,
  pub active_border_px: f32,
  pub float_process_rules: Vec<String>,
}
// L523
pub struct BackgroundConfig {
  pub active_wallpaper: Option<PathBuf>,
  pub enable_video_wallpapers: bool,
  pub auto_pause_video_when_maximized: bool,
  pub enable_depth_clock_layer: bool,
  pub show_desktop_clock: bool,
  pub show_floating_lyrics: bool,
  pub show_edge_audio_visualizer: bool,
  pub show_m3_desktop_shapes: bool,
  pub show_shimeji_pet: bool,
  pub enable_bad_apple_easter_egg: bool,
  pub show_desktop_icons: bool,
}
// L558
pub struct LockScreenConfig {
  pub enabled: bool,
  pub instant_boot_lock_mode: bool,
  pub use_windows_hello: bool,
  pub sync_wallpaper_to_native_lock: bool,
  pub blur_radius: u32,
  pub enable_frost_thaw_reveal: bool,
  pub show_weather_card: bool,
  pub show_sysinfo_card: bool,
  pub show_media_card: bool,
  pub show_resources_card: bool,
  pub show_notifications_and_dino: bool,
  pub idle_lock_seconds: u32,
}
// L595
pub struct UtilitiesConfig {
  pub enabled: bool,
  pub quick_share_enabled: bool,
  pub quick_share_device_name: String,
  pub recorder_fps: u32,
  pub quick_toggles: Vec<String>,
}
// L629
pub struct ShortcutsConfig {
  pub intercept_win_key: bool,
  pub panic_restore: String,
  pub launcher: String,
  pub search: String,
  pub overview: String,
  pub sidebar: String,
  pub utilities: String,
  pub dashboard: String,
  pub clipboard: String,
  pub emoji: String,
  pub wallpaper_switcher: String,
  pub screenshot: String,
  pub ocr_capture: String,
  pub visual_lens: String,
  pub color_picker: String,
  pub screen_record: String,
  pub lock_screen: String,
  pub toggle_float: String,
  pub custom_bindings: BTreeMap<String, String>,
}
// L680
pub struct TouchpadGesturesConfig {
  pub enabled: bool,
  pub three_finger_tap: String,
  pub three_finger_swipe_horizontal: String,
  pub three_finger_swipe_up: String,
  pub three_finger_swipe_down: String,
  pub four_finger_swipe_down: String,
  pub four_finger_tap: String,
}
// L707
pub struct AudioConfig {
  pub ui_sounds_enabled: bool,
  pub ui_sound_volume: f32,
  pub visualizer_bars: usize,
  pub visualizer_sensitivity: f32,
  pub visualizer_gravity: f32,
}
// L730
pub struct PluginsConfig {
  pub enabled_plugins: Vec<String>,
  pub allow_community_registry: bool,
}
// L738
pub struct StudioConfig {
  pub three_pane_layout: bool,
  pub show_live_preview: bool,
  pub last_opened_category: String,
}
// L757
pub struct UserPathsConfig {
  pub wallpapers_dir: Option<PathBuf>,
  pub screenshots_dir: Option<PathBuf>,
  pub recordings_dir: Option<PathBuf>,
  pub avatar_image: Option<PathBuf>,
}
```

### `crates/halcyon-config/src/store.rs` (180 LOC)
```rust
// L16
pub struct LoadOutcome {
  pub config: HalcyonConfig,
  pub created_default: bool,
  pub quarantined: Option<QuarantineRecord>,
}
// L23
pub struct ConfigStore {
  paths: HalcyonPaths,
  current: Arc<RwLock<HalcyonConfig>>,
}
// L31
pub fn open(paths: HalcyonPaths) -> Result<(Self, LoadOutcome), ConfigError>
// L43
pub fn snapshot(&self) -> HalcyonConfig
// L52
pub fn paths(&self) -> &HalcyonPaths
// L57
pub fn save(&self, next: HalcyonConfig) -> Result<(), ConfigError>
// L67
pub fn reload_from_disk(&self) -> Result<HalcyonConfig, ConfigError>
// L86
pub fn start_watcher( &self, tx: mpsc::Sender<HalcyonConfig>, ) -> Result<RecommendedWatcher, ConfigError>
```
