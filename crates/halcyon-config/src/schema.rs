//! Complete 24-domain typed configuration schema serialized to `config.toml`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::gpu_profile::GpuPowerConfig;
use crate::motion::MotionPreset;

/// Root Halcyon configuration persisted at `%APPDATA%\Halcyon\config.toml`
/// (or `./config/config.toml` in portable mode).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    pub paths: UserPathsConfig,
}

impl Default for HalcyonConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            general: GeneralConfig::default(),
            gpu_power: GpuPowerConfig::default(),
            appearance: AppearanceConfig::default(),
            motion: MotionConfig::default(),
            frame: FrameConfig::default(),
            bar: BarConfig::default(),
            dock: DockConfig::default(),
            launcher: LauncherConfig::default(),
            dashboard: DashboardConfig::default(),
            sidebar: SidebarConfig::default(),
            ai: AiConfig::default(),
            notifications: NotificationsConfig::default(),
            osd: OsdConfig::default(),
            overview: OverviewConfig::default(),
            window_manager: WindowManagerConfig::default(),
            background: BackgroundConfig::default(),
            lock_screen: LockScreenConfig::default(),
            utilities: UtilitiesConfig::default(),
            shortcuts: ShortcutsConfig::default(),
            touchpad: TouchpadGesturesConfig::default(),
            audio: AudioConfig::default(),
            plugins: PluginsConfig::default(),
            studio: StudioConfig::default(),
            paths: UserPathsConfig::default(),
        }
    }
}

/// Shell takeover strategy on Windows 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ShellTakeoverMode {
    /// Hide 100% of stock Windows UI chrome while keeping invisible Explorer plumbing alive.
    #[default]
    DeepCloak,
    /// Replace `HKCU\...\Winlogon\Shell` directly so `explorer.exe` does not auto-launch at boot.
    PureShell,
}

/// Core runtime & startup behavior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            master_enabled: false,
            takeover_mode: ShellTakeoverMode::DeepCloak,
            high_priority_boot: true,
            start_on_windows_login: true,
            check_github_updates: true,
            language: "system".to_string(),
            debug_logging: false,
            default_terminal: "wt.exe".to_string(),
            default_browser: String::new(),
        }
    }
}

/// Screen edge orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ScreenEdge {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

/// Visual materiality, color mode, typography, and optional playful overlays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            adaptive_wallpaper_chroma: true,
            active_scheme: "halcyon-quartz".to_string(),
            islands_mode: false,
            pitch_black_bezel: false,
            surface_opacity: 0.72,
            specular_hairline_opacity: 0.08,
            optical_noise_intensity: 0.015,
            font_display: "Google Sans Flex".to_string(),
            font_mono: "JetBrains Mono".to_string(),
            font_scale: 1.0,
            corner_radius: 16.0,
            sync_dwm_window_borders: true,
        }
    }
}

/// Expressive animation & spring configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionConfig {
    pub preset: MotionPreset,
    pub speed_multiplier: f32,
    pub reduce_motion: bool,
    pub interruptible_springs: bool,
    pub spring_stiffness: f32,
    pub spring_damping: f32,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            preset: MotionPreset::ButterySilk,
            speed_multiplier: 1.0,
            reduce_motion: false,
            interruptible_springs: true,
            spring_stiffness: 380.0,
            spring_damping: 32.0,
        }
    }
}

/// Outer liquid viewport border geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameConfig {
    pub enabled: bool,
    pub thickness_px: f32,
    pub inner_radius_px: f32,
    pub fillet_smooth_k: f32,
    pub reserve_workarea: bool,
}

impl Default for FrameConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            thickness_px: 8.0,
            inner_radius_px: 22.0,
            fillet_smooth_k: 24.0,
            reserve_workarea: true,
        }
    }
}

/// 4-edge Bar configuration and drag-and-drop widget zone layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            edge: ScreenEdge::Left,
            thickness_px: 44.0,
            show_on_all_monitors: true,
            drag_drop_edit_enabled: true,
            left_widgets: vec![
                "logo".to_string(),
                "workspaces".to_string(),
                "layoutToggle".to_string(),
            ],
            center_widgets: vec!["media".to_string()],
            right_widgets: vec![
                "peripheralBattery".to_string(),
                "gpuModePill".to_string(),
                "tray".to_string(),
                "statusIcons".to_string(),
                "notificationsIndicator".to_string(),
                "clock".to_string(),
                "power".to_string(),
            ],
        }
    }
}

/// Independent or bar-integrated macOS-style magnifying dock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockConfig {
    pub enabled: bool,
    pub edge: ScreenEdge,
    pub detached_island: bool,
    pub intellihide: bool,
    pub icon_size_px: f32,
    pub magnification_scale: f32,
    pub pinned_apps: Vec<String>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            edge: ScreenEdge::Bottom,
            detached_island: true,
            intellihide: true,
            icon_size_px: 42.0,
            magnification_scale: 1.45,
            pinned_apps: vec![
                "explorer.exe".to_string(),
                "wt.exe".to_string(),
                "halcyon.exe".to_string(),
            ],
        }
    }
}

/// Wallpaper switcher presentation layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WallpaperSwitcherLayout {
    BottomStrip,
    #[default]
    SlantedCarousel3d,
    HexagonalHoneycomb,
}

/// Command / App / Clipboard / Emoji / Wallpaper Launcher configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub fuzzy_matching: bool,
    pub enable_math_qalculator: bool,
    pub max_clipboard_entries: usize,
    pub wallpaper_layout: WallpaperSwitcherLayout,
    pub show_favorites_rail: bool,
    pub window_switcher_grid: bool,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            fuzzy_matching: true,
            enable_math_qalculator: true,
            max_clipboard_entries: 120,
            wallpaper_layout: WallpaperSwitcherLayout::SlantedCarousel3d,
            show_favorites_rail: true,
            window_switcher_grid: true,
        }
    }
}

/// Top-edge Monitor Dashboard configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DashboardConfig {
    pub enabled: bool,
    pub default_tab: String,
    pub enable_conpty_terminal: bool,
    pub enable_wallhaven_tab: bool,
    pub telemetry_poll_ms: u64,
    pub weather_city: String,
    pub use_celsius: bool,
}

impl Default for DashboardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            default_tab: "dash".to_string(),
            enable_conpty_terminal: true,
            enable_wallhaven_tab: true,
            telemetry_poll_ms: 1000,
            weather_city: "auto".to_string(),
            use_celsius: true,
        }
    }
}

/// Right-edge Notification, AI & News Sidebar configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarConfig {
    pub enabled: bool,
    pub width_px: u32,
    pub enable_news_tab: bool,
    pub enable_dino_game: bool,
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            width_px: 420,
            enable_news_tab: true,
            enable_dino_game: true,
        }
    }
}

/// Local Ollama & Cloud AI Assistant settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    pub provider: String,
    pub endpoint_url: String,
    pub model: String,
    pub allow_shell_tool_calls: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: "ollama".to_string(),
            endpoint_url: "http://127.0.0.1:11434".to_string(),
            model: "gemma3:4b".to_string(),
            allow_shell_tool_calls: true,
        }
    }
}

/// Windows 11 notification bridge & DND rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsConfig {
    pub enabled: bool,
    pub toast_timeout_ms: u32,
    pub group_by_application: bool,
    pub user_dnd: bool,
    pub sound_file: String,
    pub muted_apps: Vec<String>,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            toast_timeout_ms: 4500,
            group_by_application: true,
            user_dnd: false,
            sound_file: "notifications/Polaris.wav".to_string(),
            muted_apps: Vec::new(),
        }
    }
}

/// Selectable Volume / Brightness OSD presentation styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum OsdStyle {
    #[default]
    EdgeLiquid,
    Pill,
    Compact,
    Radial,
    FloatingCard,
    MinimalBar,
}

/// Volume & Brightness OSD settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OsdConfig {
    pub enabled: bool,
    pub suppress_native_windows_osd: bool,
    pub style: OsdStyle,
    pub hide_delay_ms: u32,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            suppress_native_windows_osd: true,
            style: OsdStyle::EdgeLiquid,
            hide_delay_ms: 1800,
        }
    }
}

/// `Win+Tab` Workspace Overview settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverviewConfig {
    pub enabled: bool,
    pub live_dwm_thumbnails: bool,
    pub show_window_inspector: bool,
    pub zoom_scale: f32,
}

impl Default for OverviewConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            live_dwm_thumbnails: true,
            show_window_inspector: true,
            zoom_scale: 0.78,
        }
    }
}

/// Default layout mode for workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WindowLayoutMode {
    #[default]
    Floating,
    Dwindle,
    MasterStack,
    Monocle,
}

/// Hybrid Window Manager configuration (including persistent `Ctrl+Drag` Tear-Off Floating).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for WindowManagerConfig {
    fn default() -> Self {
        Self {
            default_layout: WindowLayoutMode::Floating,
            workspace_count: 5,
            inner_gap_px: 8.0,
            outer_gap_px: 8.0,
            ctrl_drag_tear_off_float: true,
            snap_back_to_tile_on_edge_drop: true,
            auto_float_dialogs_and_games: true,
            active_border_px: 2.0,
            float_process_rules: vec![
                "taskmgr.exe".to_string(),
                "calc.exe".to_string(),
                "calculatorapp.exe".to_string(),
                "msiexec.exe".to_string(),
            ],
        }
    }
}

/// Wallpaper, lyrics, desktop clock, and optional playful desktop modules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            active_wallpaper: None,
            enable_video_wallpapers: true,
            auto_pause_video_when_maximized: true,
            enable_depth_clock_layer: false,
            show_desktop_clock: true,
            show_floating_lyrics: false,
            show_edge_audio_visualizer: true,
            show_m3_desktop_shapes: false,
            show_shimeji_pet: false,
            enable_bad_apple_easter_egg: false,
            show_desktop_icons: false,
        }
    }
}

/// 3-Column Frosted Lock Screen & Windows Hello settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for LockScreenConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            instant_boot_lock_mode: false,
            use_windows_hello: true,
            sync_wallpaper_to_native_lock: true,
            blur_radius: 64,
            enable_frost_thaw_reveal: true,
            show_weather_card: true,
            show_sysinfo_card: true,
            show_media_card: true,
            show_resources_card: true,
            show_notifications_and_dino: true,
            idle_lock_seconds: 0,
        }
    }
}

/// Utilities drawer toggles, timers, recorder, and Nearby Quick Share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UtilitiesConfig {
    pub enabled: bool,
    pub quick_share_enabled: bool,
    pub quick_share_device_name: String,
    pub recorder_fps: u32,
    pub quick_toggles: Vec<String>,
}

impl Default for UtilitiesConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            quick_share_enabled: true,
            quick_share_device_name: "Halcyon-PC".to_string(),
            recorder_fps: 60,
            quick_toggles: vec![
                "wifi".to_string(),
                "bluetooth".to_string(),
                "mic".to_string(),
                "gpuMode".to_string(),
                "gamingMode".to_string(),
                "tilingMode".to_string(),
                "nightLight".to_string(),
                "keepAwake".to_string(),
                "dnd".to_string(),
                "quickShare".to_string(),
            ],
        }
    }
}

/// Global keyboard shortcuts (preserving `Ctrl+Shift+Alt+R` Panic Restore).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            intercept_win_key: true,
            panic_restore: "Ctrl+Shift+Alt+R".to_string(),
            launcher: "Win".to_string(),
            search: "Win+S".to_string(),
            overview: "Win+Tab".to_string(),
            sidebar: "Win+N".to_string(),
            utilities: "Win+A".to_string(),
            dashboard: "Win+D".to_string(),
            clipboard: "Win+V".to_string(),
            emoji: "Win+Shift+V".to_string(),
            wallpaper_switcher: "Win+X".to_string(),
            screenshot: "Win+Shift+S".to_string(),
            ocr_capture: "Win+Shift+D".to_string(),
            visual_lens: "Win+Shift+A".to_string(),
            color_picker: "Win+Shift+C".to_string(),
            screen_record: "Win+Ctrl+S".to_string(),
            lock_screen: "Win+L".to_string(),
            toggle_float: "Win+F".to_string(),
            custom_bindings: BTreeMap::new(),
        }
    }
}

/// Windows Precision Touchpad multi-finger gesture bindings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchpadGesturesConfig {
    pub enabled: bool,
    pub three_finger_tap: String,
    pub three_finger_swipe_horizontal: String,
    pub three_finger_swipe_up: String,
    pub three_finger_swipe_down: String,
    pub four_finger_swipe_down: String,
    pub four_finger_tap: String,
}

impl Default for TouchpadGesturesConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            three_finger_tap: "open_search".to_string(),
            three_finger_swipe_horizontal: "scrub_workspaces".to_string(),
            three_finger_swipe_up: "open_overview".to_string(),
            three_finger_swipe_down: "show_desktop".to_string(),
            four_finger_swipe_down: "open_dashboard".to_string(),
            four_finger_tap: "open_sidebar".to_string(),
        }
    }
}

/// Audio visualizer & interaction soundscape settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub ui_sounds_enabled: bool,
    pub ui_sound_volume: f32,
    pub visualizer_bars: usize,
    pub visualizer_sensitivity: f32,
    pub visualizer_gravity: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            ui_sounds_enabled: true,
            ui_sound_volume: 0.65,
            visualizer_bars: 48,
            visualizer_sensitivity: 1.0,
            visualizer_gravity: 0.82,
        }
    }
}

/// Installed plugin manifests and enabled list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginsConfig {
    pub enabled_plugins: Vec<String>,
    pub allow_community_registry: bool,
}

/// Halcyon Studio GUI preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioConfig {
    pub three_pane_layout: bool,
    pub show_live_preview: bool,
    pub last_opened_category: String,
}

impl Default for StudioConfig {
    fn default() -> Self {
        Self {
            three_pane_layout: true,
            show_live_preview: true,
            last_opened_category: "appearance".to_string(),
        }
    }
}

/// User-overridable media/wallpaper/screenshot output directories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UserPathsConfig {
    pub wallpapers_dir: Option<PathBuf>,
    pub screenshots_dir: Option<PathBuf>,
    pub recordings_dir: Option<PathBuf>,
    pub avatar_image: Option<PathBuf>,
}
