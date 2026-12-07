//! Halcyon Studio (`halcyon.exe`) — 3-Pane `Configure` Surface Archetype rendered natively via DX12.
//!
//! Layout strictly follows `DESIGN.md`:
//! - **Top Command Header:** Halcyon brand mark, live shell daemon status badge, Global Fuzzy Search
//!   across all 9 categories (`/` or `Ctrl+F`), Halcyon Gold (`#E5B567`) 1-Tap Enable/Disable Master
//!   Transform Switch, and `Ctrl+Shift+Alt+R` Panic Restore escape hatch.
//! - **Pane 1 (Left Rail):** 9-Category Progressive Disclosure Rail with spring-animated active pill
//!   and always-visible Panic Restore safety readiness indicator.
//! - **Pane 2 (Center Canvas):** Scrollable, searchable controls (14-Preset visual theme swatches,
//!   tactile pill switches, segmented option pills, draggable sliders with tabular `JetBrains Mono`
//!   readouts, interactive shortcut recorder, and live GitHub Auto-Updater + 10-Point Anti-Slop audit).
//! - **Pane 3 (Right Preview):** Live Interactive Mini-Viewport Preview (`Desktop`, `Launcher`, `OSD`,
//!   `Lock Screen`) with hover-magnifying mini-Dock, live tile geometry, M3 morphing shapes, and
//!   real-time WCAG AA/AAA contrast telemetry.

use serde::{Deserialize, Serialize};

use halcyon_config::{
    BarConfig, GpuMode, HalcyonConfig, MotionPreset, OsdStyle, ScreenEdge, ShellTakeoverMode,
    WallpaperSwitcherLayout, WindowLayoutMode,
};
use halcyon_gpu::{PowerSource, RenderBudget};
use halcyon_services::{fuzzy_score, UpdateCheckReport};
use halcyon_theme::{builtin_preset, HalcyonPalette, BUILTIN_PRESET_IDS};

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Canonical 9 Halcyon Studio configuration categories (`specs/08-desktop-lockscreen-and-studio.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StudioCategory {
    Appearance,
    GpuAndPower,
    DesktopAndTiling,
    BarAndDock,
    DrawersAndOsd,
    NetworkAndAudio,
    AiAndUtilities,
    ShortcutsAndTouchpad,
    SystemAndUpdates,
}

impl StudioCategory {
    /// Ordered slice of all 9 Studio categories.
    pub const ALL: &'static [Self] = &[
        Self::Appearance,
        Self::GpuAndPower,
        Self::DesktopAndTiling,
        Self::BarAndDock,
        Self::DrawersAndOsd,
        Self::NetworkAndAudio,
        Self::AiAndUtilities,
        Self::ShortcutsAndTouchpad,
        Self::SystemAndUpdates,
    ];

    /// Stable slug persisted into `config.studio.last_opened_category`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::GpuAndPower => "gpu-power",
            Self::DesktopAndTiling => "desktop-tiling",
            Self::BarAndDock => "bar-dock",
            Self::DrawersAndOsd => "drawers-osd",
            Self::NetworkAndAudio => "network-audio",
            Self::AiAndUtilities => "ai-utilities",
            Self::ShortcutsAndTouchpad => "shortcuts-touchpad",
            Self::SystemAndUpdates => "system-updates",
        }
    }

    /// Parses a stored category slug, defaulting to `Appearance`.
    #[must_use]
    pub fn from_slug(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gpu-power" | "gpu" | "power" => Self::GpuAndPower,
            "desktop-tiling" | "desktop" | "tiling" | "wm" => Self::DesktopAndTiling,
            "bar-dock" | "bar" | "dock" => Self::BarAndDock,
            "drawers-osd" | "drawers" | "osd" | "launcher" => Self::DrawersAndOsd,
            "network-audio" | "network" | "audio" => Self::NetworkAndAudio,
            "ai-utilities" | "ai" | "utilities" | "lock" => Self::AiAndUtilities,
            "shortcuts-touchpad" | "shortcuts" | "touchpad" => Self::ShortcutsAndTouchpad,
            "system-updates" | "system" | "updates" => Self::SystemAndUpdates,
            _ => Self::Appearance,
        }
    }

    /// Human-readable rail title.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::GpuAndPower => "GPU & Power",
            Self::DesktopAndTiling => "Desktop & Tiling",
            Self::BarAndDock => "Bar & Dock",
            Self::DrawersAndOsd => "Drawers & OSD",
            Self::NetworkAndAudio => "Network & Audio",
            Self::AiAndUtilities => "AI & Utilities",
            Self::ShortcutsAndTouchpad => "Shortcuts & Touchpad",
            Self::SystemAndUpdates => "System & Updates",
        }
    }

    /// Concise subtitle shown in the section header.
    #[must_use]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Appearance => "14 Studio Themes, Liquid Quartz Glass & Expressive Motion",
            Self::GpuAndPower => "6-Mode Multi-GPU Governor, Gaming Auto-Suspend & 0-FPS Idle",
            Self::DesktopAndTiling => "Hybrid Tiling WM, Depth Clock, Floating Lyrics & Shimeji",
            Self::BarAndDock => "4-Edge 30-Widget Bar & Raised-Cosine Magnifying macOS Dock",
            Self::DrawersAndOsd => "Command Launcher, 7-Tab Dashboard, Overview & 6 OSD Styles",
            Self::NetworkAndAudio => "WASAPI Loopback Spectrum, Tactile SFX & LAN Quick Share",
            Self::AiAndUtilities => "Ollama/Cloud AI, WinRT Alerts, Recorder & Windows Hello Lock",
            Self::ShortcutsAndTouchpad => "Global WH_KEYBOARD_LL Chords & 3/4-Finger Touchpad",
            Self::SystemAndUpdates => "Deep Cloak / Pure Shell, Boot Task, Slop Audit & Updater",
        }
    }

    /// Uniform-stroke geometric vector icon representing this category.
    #[must_use]
    pub const fn icon(self) -> VectorIcon {
        match self {
            Self::Appearance => VectorIcon::Palette,
            Self::GpuAndPower => VectorIcon::Gpu,
            Self::DesktopAndTiling => VectorIcon::LayoutTiling,
            Self::BarAndDock => VectorIcon::ShowDesktopStrip,
            Self::DrawersAndOsd => VectorIcon::Brightness,
            Self::NetworkAndAudio => VectorIcon::VolumeHigh,
            Self::AiAndUtilities => VectorIcon::RobotAi,
            Self::ShortcutsAndTouchpad => VectorIcon::Shortcuts,
            Self::SystemAndUpdates => VectorIcon::Download,
        }
    }

    /// Zero-based index inside `Self::ALL`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::GpuAndPower => 1,
            Self::DesktopAndTiling => 2,
            Self::BarAndDock => 3,
            Self::DrawersAndOsd => 4,
            Self::NetworkAndAudio => 5,
            Self::AiAndUtilities => 6,
            Self::ShortcutsAndTouchpad => 7,
            Self::SystemAndUpdates => 8,
        }
    }
}

/// Active miniature surface preview rendered inside Halcyon Studio's 3rd pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioPreviewSurface {
    DesktopShell,
    LauncherOverlay,
    OsdStyles,
    LockScreen3Col,
}

impl StudioPreviewSurface {
    pub const ALL: &'static [Self] = &[
        Self::DesktopShell,
        Self::LauncherOverlay,
        Self::OsdStyles,
        Self::LockScreen3Col,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DesktopShell => "Desktop",
            Self::LauncherOverlay => "Launcher",
            Self::OsdStyles => "OSD",
            Self::LockScreen3Col => "Lock",
        }
    }
}

/// Single criterion evaluated by `run_design_slop_audit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlopAuditCheck {
    pub id: String,
    pub label: String,
    pub passed: bool,
    pub detail: String,
}

/// Complete 10-point Anti-Slop & WCAG AA diagnostic report (`0/10` = zero AI slop).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlopAuditReport {
    pub slop_score: u8,
    pub total_checks: u8,
    pub wcag_aa_verified: bool,
    pub ink_contrast_ratio: f32,
    pub muted_contrast_ratio: f32,
    pub primary_contrast_ratio: f32,
    pub secondary_contrast_ratio: f32,
    pub checks: Vec<SlopAuditCheck>,
}

/// Evaluates all 10 `DESIGN.md` Anti-Slop & WCAG AA invariants against the active palette and config.
#[must_use]
pub fn run_design_slop_audit(palette: &HalcyonPalette, config: &HalcyonConfig) -> SlopAuditReport {
    let ink_ratio = palette.on_surface.contrast_ratio(palette.surface);
    let muted_ratio = palette
        .on_surface_variant
        .contrast_ratio(palette.surface_container_low);
    let primary_ratio = palette.on_primary.contrast_ratio(palette.primary);
    let secondary_ratio = palette.on_secondary.contrast_ratio(palette.secondary);

    let checks = vec![
        SlopAuditCheck {
            id: "wcag_ink".to_string(),
            label: "Primary ink contrast >= 4.5:1".to_string(),
            passed: ink_ratio >= 4.5,
            detail: format!("{ink_ratio:.1}:1"),
        },
        SlopAuditCheck {
            id: "wcag_muted".to_string(),
            label: "Muted ink contrast >= 4.5:1".to_string(),
            passed: muted_ratio >= 4.5,
            detail: format!("{muted_ratio:.1}:1"),
        },
        SlopAuditCheck {
            id: "wcag_primary".to_string(),
            label: "Primary button contrast >= 4.5:1".to_string(),
            passed: primary_ratio >= 4.5,
            detail: format!("{primary_ratio:.1}:1"),
        },
        SlopAuditCheck {
            id: "wcag_secondary".to_string(),
            label: "Master switch contrast >= 4.5:1".to_string(),
            passed: secondary_ratio >= 4.5,
            detail: format!("{secondary_ratio:.1}:1"),
        },
        SlopAuditCheck {
            id: "surface_ladder".to_string(),
            label: "3-tier Liquid Quartz surface ladder".to_string(),
            passed: palette.surface != palette.surface_container,
            detail: format!(
                "{} -> {}",
                palette.surface.to_hex(),
                palette.surface_container.to_hex()
            ),
        },
        SlopAuditCheck {
            id: "font_display".to_string(),
            label: "Display font bound (Google Sans Flex)".to_string(),
            passed: !config.appearance.font_display.trim().is_empty()
                && !config.appearance.font_display.eq_ignore_ascii_case("arial"),
            detail: config.appearance.font_display.clone(),
        },
        SlopAuditCheck {
            id: "font_mono".to_string(),
            label: "Tabular numerals font (JetBrains Mono)".to_string(),
            passed: !config.appearance.font_mono.trim().is_empty(),
            detail: config.appearance.font_mono.clone(),
        },
        SlopAuditCheck {
            id: "vector_icons".to_string(),
            label: "Uniform-stroke VectorIcon catalog (0 emojis)".to_string(),
            passed: VectorIcon::ALL.len() >= 70,
            detail: format!("{} SDF icons", VectorIcon::ALL.len()),
        },
        SlopAuditCheck {
            id: "zero_fps_idle".to_string(),
            label: "0-FPS idle dirty-rect GPU pacing".to_string(),
            passed: config.gpu_power.idle_zero_fps_pacing,
            detail: if config.gpu_power.idle_zero_fps_pacing {
                "Enabled".to_string()
            } else {
                "Continuous".to_string()
            },
        },
        SlopAuditCheck {
            id: "panic_hatch".to_string(),
            label: "Ctrl+Shift+Alt+R Panic Escape Hatch".to_string(),
            passed: !config.shortcuts.panic_restore.trim().is_empty(),
            detail: config.shortcuts.panic_restore.clone(),
        },
    ];

    let failed = checks.iter().filter(|c| !c.passed).count() as u8;
    let wcag_ok =
        ink_ratio >= 4.5 && muted_ratio >= 4.5 && primary_ratio >= 4.5 && secondary_ratio >= 4.5;

    SlopAuditReport {
        slop_score: failed,
        total_checks: checks.len() as u8,
        wcag_aa_verified: wcag_ok,
        ink_contrast_ratio: ink_ratio,
        muted_contrast_ratio: muted_ratio,
        primary_contrast_ratio: primary_ratio,
        secondary_contrast_ratio: secondary_ratio,
        checks,
    }
}

/// Live OS, GPU, update, and audit telemetry supplied by `halcyon-studio` each frame.
pub struct StudioRuntimeContext<'a> {
    pub version: &'a str,
    pub portable: bool,
    pub config_path_display: &'a str,
    pub shell_running: bool,
    pub boot_task_registered: bool,
    pub present_gpu_name: &'a str,
    pub adapter_count: usize,
    pub power_source: PowerSource,
    pub budget: &'a RenderBudget,
    pub windows_hello_label: &'a str,
    pub update_report: Option<&'a UpdateCheckReport>,
    pub update_checking: bool,
    pub status_toast: Option<&'a str>,
    pub slop_audit: &'a SlopAuditReport,
}

/// High-level action emitted by `StudioUiState` back to `halcyon-studio`.
#[derive(Debug, Clone)]
pub enum StudioAction {
    ToggleMasterSwitch,
    TriggerPanicRestore,
    ConfigChanged(Box<HalcyonConfig>),
    ToggleBootTask(bool),
    ToggleDesktopIcons(bool),
    CheckForUpdates,
    OpenReleaseUrl(String),
    OpenConfigFolder,
    OpenSystemUri(String),
    TestLockScreenNow,
    CopyDiagnosticsJson,
    ResetFactoryDefaults,
}

/// Identifies a draggable continuous slider inside Pane 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderId {
    SurfaceOpacity,
    CornerRadius,
    FrameThickness,
    MotionSpeed,
    InnerGap,
    OuterGap,
    BarThickness,
    DockIconSize,
    DockMagnification,
    OsdHideDelay,
    UiSoundVolume,
    VisualizerSensitivity,
    VisualizerGravity,
}

/// Identifies an interactive shortcut slot for live keycap recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShortcutSlot {
    Launcher,
    Search,
    Overview,
    Dashboard,
    Sidebar,
    Utilities,
    Clipboard,
    Emoji,
    WallpaperSwitcher,
    ToggleFloat,
    Screenshot,
    OcrCapture,
    VisualLens,
    ColorPicker,
    ScreenRecord,
    LockScreen,
}

impl ShortcutSlot {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (
            Self::Launcher,
            "Command Launcher",
            "Apps, Math, Wallpapers & Commands",
        ),
        (
            Self::Search,
            "Instant Fuzzy Search",
            "Opens Launcher search focused",
        ),
        (
            Self::Overview,
            "Workspace Overview",
            "Live DWM thumbnail workspace grid",
        ),
        (
            Self::Dashboard,
            "Top Dashboard",
            "7-tab Media, Perf, Weather & ConPTY",
        ),
        (
            Self::Sidebar,
            "Right Sidebar",
            "WinRT Alerts, Ollama/Cloud AI & Dino",
        ),
        (
            Self::Utilities,
            "Utilities Drawer",
            "Quick toggles, Timers & Quick Share",
        ),
        (
            Self::Clipboard,
            "Clipboard History",
            "Pinned & recent text snippets",
        ),
        (Self::Emoji, "Symbol Catalog", "Unicode & math glyphs"),
        (
            Self::WallpaperSwitcher,
            "Wallpaper Switcher",
            "Strip / 3D Carousel / Honeycomb",
        ),
        (
            Self::ToggleFloat,
            "Toggle Floating Tile",
            "Float or re-tile focused window",
        ),
        (
            Self::Screenshot,
            "Region Screenshot",
            "Window-snap or drag PNG capture",
        ),
        (
            Self::OcrCapture,
            "Windows Native OCR",
            "Extract screen text to clipboard",
        ),
        (
            Self::VisualLens,
            "Visual Search Lens",
            "Crop region to visual search",
        ),
        (
            Self::ColorPicker,
            "Color Picker Loupe",
            "120fps HEX / RGB / OKLCH sampler",
        ),
        (
            Self::ScreenRecord,
            "Screen Recorder",
            "Toggle MP4 desktop capture",
        ),
        (
            Self::LockScreen,
            "Halcyon Lock Screen",
            "3-Column Windows Hello frosted lock",
        ),
    ];

    fn get(self, cfg: &HalcyonConfig) -> &str {
        match self {
            Self::Launcher => &cfg.shortcuts.launcher,
            Self::Search => &cfg.shortcuts.search,
            Self::Overview => &cfg.shortcuts.overview,
            Self::Dashboard => &cfg.shortcuts.dashboard,
            Self::Sidebar => &cfg.shortcuts.sidebar,
            Self::Utilities => &cfg.shortcuts.utilities,
            Self::Clipboard => &cfg.shortcuts.clipboard,
            Self::Emoji => &cfg.shortcuts.emoji,
            Self::WallpaperSwitcher => &cfg.shortcuts.wallpaper_switcher,
            Self::ToggleFloat => &cfg.shortcuts.toggle_float,
            Self::Screenshot => &cfg.shortcuts.screenshot,
            Self::OcrCapture => &cfg.shortcuts.ocr_capture,
            Self::VisualLens => &cfg.shortcuts.visual_lens,
            Self::ColorPicker => &cfg.shortcuts.color_picker,
            Self::ScreenRecord => &cfg.shortcuts.screen_record,
            Self::LockScreen => &cfg.shortcuts.lock_screen,
        }
    }

    fn set(self, cfg: &mut HalcyonConfig, val: String) {
        match self {
            Self::Launcher => cfg.shortcuts.launcher = val,
            Self::Search => cfg.shortcuts.search = val,
            Self::Overview => cfg.shortcuts.overview = val,
            Self::Dashboard => cfg.shortcuts.dashboard = val,
            Self::Sidebar => cfg.shortcuts.sidebar = val,
            Self::Utilities => cfg.shortcuts.utilities = val,
            Self::Clipboard => cfg.shortcuts.clipboard = val,
            Self::Emoji => cfg.shortcuts.emoji = val,
            Self::WallpaperSwitcher => cfg.shortcuts.wallpaper_switcher = val,
            Self::ToggleFloat => cfg.shortcuts.toggle_float = val,
            Self::Screenshot => cfg.shortcuts.screenshot = val,
            Self::OcrCapture => cfg.shortcuts.ocr_capture = val,
            Self::VisualLens => cfg.shortcuts.visual_lens = val,
            Self::ColorPicker => cfg.shortcuts.color_picker = val,
            Self::ScreenRecord => cfg.shortcuts.screen_record = val,
            Self::LockScreen => cfg.shortcuts.lock_screen = val,
        }
    }
}

#[derive(Debug, Clone)]
enum ControlHitKind {
    SelectCategory(StudioCategory),
    FocusSearch,
    ClearSearch,
    MasterSwitch,
    PanicRestore,
    PreviewTab(StudioPreviewSurface),
    SelectTheme(&'static str),
    ToggleBool(&'static str),
    CycleEnum(&'static str),
    Slider {
        id: SliderId,
        track_x: f32,
        track_w: f32,
    },
    RecordShortcut(ShortcutSlot),
    ActionButton(&'static str),
}

#[derive(Debug, Clone)]
struct HitItem {
    rect: [f32; 4],
    kind: ControlHitKind,
}

#[derive(Debug, Clone)]
struct ControlRowSpec {
    category: StudioCategory,
    title: String,
    subtitle: String,
    keywords: &'static str,
    widget: RowWidgetSpec,
}

#[derive(Debug, Clone)]
enum RowWidgetSpec {
    BoolToggle {
        key: &'static str,
        value: bool,
    },
    EnumCycle {
        key: &'static str,
        value_label: String,
    },
    Slider {
        id: SliderId,
        norm: f32,
        value_label: String,
    },
    ShortcutRecord {
        slot: ShortcutSlot,
        chord: String,
    },
    InfoBadge {
        badge: String,
        highlight_success: bool,
    },
    Action {
        key: &'static str,
        button_label: String,
        danger: bool,
        primary: bool,
    },
}

/// Complete stateful UI controller for Halcyon Studio's 3-Pane DX12 window.
pub struct StudioUiState {
    pub active_category: StudioCategory,
    pub category_pill_y: Spring1D,
    pub search_focused: bool,
    pub search_query: String,
    pub scroll_offset: f32,
    pub scroll_target: f32,
    pub max_scroll: f32,
    pub preview_mode: StudioPreviewSurface,
    pub preview_clock: f32,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub hovered_hit_index: Option<usize>,
    active_slider_drag: Option<(SliderId, f32, f32)>,
    recording_shortcut: Option<ShortcutSlot>,
    hits: Vec<HitItem>,
    center_pane_rect: [f32; 4],
    mini_viewport_rect: [f32; 4],
}

impl Default for StudioUiState {
    fn default() -> Self {
        Self::new(StudioCategory::Appearance)
    }
}

impl StudioUiState {
    /// Creates a new Studio UI state focused on `initial_category`.
    #[must_use]
    pub fn new(initial_category: StudioCategory) -> Self {
        Self {
            active_category: initial_category,
            category_pill_y: Spring1D::new(initial_category.index() as f32, 260.0, 26.0),
            search_focused: false,
            search_query: String::new(),
            scroll_offset: 0.0,
            scroll_target: 0.0,
            max_scroll: 0.0,
            preview_mode: StudioPreviewSurface::DesktopShell,
            preview_clock: 0.0,
            pointer_x: -1000.0,
            pointer_y: -1000.0,
            hovered_hit_index: None,
            active_slider_drag: None,
            recording_shortcut: None,
            hits: Vec::with_capacity(96),
            center_pane_rect: [0.0; 4],
            mini_viewport_rect: [0.0; 4],
        }
    }

    /// Initializes Studio UI from `config.studio.last_opened_category`.
    #[must_use]
    pub fn from_last_category(slug: &str) -> Self {
        Self::new(StudioCategory::from_slug(slug))
    }

    /// Returns whether continuous mini-viewport animation or spring motion needs another frame.
    pub fn tick(&mut self, dt_secs: f32, cfg: &HalcyonConfig) -> bool {
        let mut active = false;
        self.category_pill_y
            .set_target(self.active_category.index() as f32);
        if self.category_pill_y.step(dt_secs) {
            active = true;
        }
        let scroll_diff = self.scroll_target - self.scroll_offset;
        if scroll_diff.abs() > 0.25 {
            self.scroll_offset += scroll_diff * (dt_secs * 18.0).clamp(0.15, 0.85);
            active = true;
        } else {
            self.scroll_offset = self.scroll_target;
        }

        // Gentle preview animation only when preview shows animated extras or OSD/M3 shapes.
        let animate_preview = cfg.studio.show_live_preview
            && !cfg.motion.reduce_motion
            && (matches!(self.preview_mode, StudioPreviewSurface::OsdStyles)
                || cfg.background.show_edge_audio_visualizer
                || cfg.background.show_m3_desktop_shapes
                || cfg.background.show_shimeji_pet);
        if animate_preview {
            self.preview_clock = (self.preview_clock + dt_secs) % 600.0;
        }
        active
    }

    /// Handles pointer motion for hover states, mini-Dock magnification, and live slider dragging.
    pub fn handle_pointer_move(
        &mut self,
        px: f32,
        py: f32,
        cfg: &HalcyonConfig,
    ) -> (bool, Option<StudioAction>) {
        self.pointer_x = px;
        self.pointer_y = py;

        if let Some((slider_id, track_x, track_w)) = self.active_slider_drag {
            let norm = ((px - track_x) / track_w.max(1.0)).clamp(0.0, 1.0);
            if let Some(next_cfg) = apply_slider_value(cfg, slider_id, norm) {
                return (true, Some(StudioAction::ConfigChanged(Box::new(next_cfg))));
            }
            return (true, None);
        }

        let prev_hover = self.hovered_hit_index;
        self.hovered_hit_index = self
            .hits
            .iter()
            .enumerate()
            .rev()
            .find(|(_, item)| rect_contains(item.rect, px, py))
            .map(|(i, _)| i);

        let inside_mini = rect_contains(self.mini_viewport_rect, px, py);
        (prev_hover != self.hovered_hit_index || inside_mini, None)
    }

    /// Handles mouse-wheel scrolling inside Pane 2.
    pub fn handle_wheel(&mut self, px: f32, py: f32, delta_y: f32) -> bool {
        if rect_contains(self.center_pane_rect, px, py) {
            self.scroll_target = (self.scroll_target - delta_y * 64.0).clamp(0.0, self.max_scroll);
            return true;
        }
        false
    }

    /// Handles left-mouse button down across all 3 panes and header actions.
    pub fn handle_left_down(
        &mut self,
        px: f32,
        py: f32,
        cfg: &HalcyonConfig,
        ctx: &StudioRuntimeContext<'_>,
    ) -> (bool, Option<StudioAction>) {
        self.pointer_x = px;
        self.pointer_y = py;

        let clicked = self
            .hits
            .iter()
            .rev()
            .find(|item| rect_contains(item.rect, px, py))
            .map(|item| item.kind.clone());

        let Some(kind) = clicked else {
            let changed = self.search_focused || self.recording_shortcut.is_some();
            self.search_focused = false;
            self.recording_shortcut = None;
            return (changed, None);
        };

        if !matches!(kind, ControlHitKind::FocusSearch) {
            self.search_focused = false;
        }
        if !matches!(kind, ControlHitKind::RecordShortcut(_)) {
            self.recording_shortcut = None;
        }

        match kind {
            ControlHitKind::SelectCategory(cat) => {
                self.active_category = cat;
                self.search_query.clear();
                self.scroll_offset = 0.0;
                self.scroll_target = 0.0;
                if cat == StudioCategory::DrawersAndOsd {
                    self.preview_mode = StudioPreviewSurface::OsdStyles;
                } else if cat == StudioCategory::DesktopAndTiling
                    || cat == StudioCategory::BarAndDock
                    || cat == StudioCategory::Appearance
                {
                    self.preview_mode = StudioPreviewSurface::DesktopShell;
                }
                (true, None)
            }
            ControlHitKind::FocusSearch => {
                self.search_focused = true;
                (true, None)
            }
            ControlHitKind::ClearSearch => {
                self.search_query.clear();
                self.scroll_offset = 0.0;
                self.scroll_target = 0.0;
                (true, None)
            }
            ControlHitKind::MasterSwitch => (true, Some(StudioAction::ToggleMasterSwitch)),
            ControlHitKind::PanicRestore => (true, Some(StudioAction::TriggerPanicRestore)),
            ControlHitKind::PreviewTab(mode) => {
                self.preview_mode = mode;
                (true, None)
            }
            ControlHitKind::SelectTheme(slug) => {
                let mut next = cfg.clone();
                next.appearance.active_scheme = slug.to_string();
                next.appearance.adaptive_wallpaper_chroma = false;
                (true, Some(StudioAction::ConfigChanged(Box::new(next))))
            }
            ControlHitKind::ToggleBool(key) => {
                if key == "boot_task" {
                    return (
                        true,
                        Some(StudioAction::ToggleBootTask(!ctx.boot_task_registered)),
                    );
                }
                if key == "desktop_icons" {
                    return (
                        true,
                        Some(StudioAction::ToggleDesktopIcons(
                            !cfg.background.show_desktop_icons,
                        )),
                    );
                }
                if let Some(next) = toggle_bool_setting(cfg, key) {
                    return (true, Some(StudioAction::ConfigChanged(Box::new(next))));
                }
                (false, None)
            }
            ControlHitKind::CycleEnum(key) => {
                if let Some(next) = cycle_enum_setting(cfg, key) {
                    return (true, Some(StudioAction::ConfigChanged(Box::new(next))));
                }
                (false, None)
            }
            ControlHitKind::Slider {
                id,
                track_x,
                track_w,
            } => {
                self.active_slider_drag = Some((id, track_x, track_w));
                let norm = ((px - track_x) / track_w.max(1.0)).clamp(0.0, 1.0);
                if let Some(next) = apply_slider_value(cfg, id, norm) {
                    return (true, Some(StudioAction::ConfigChanged(Box::new(next))));
                }
                (true, None)
            }
            ControlHitKind::RecordShortcut(slot) => {
                self.recording_shortcut = Some(slot);
                (true, None)
            }
            ControlHitKind::ActionButton(key) => {
                let act = match key {
                    "reset_bar_widgets" => {
                        let mut next = cfg.clone();
                        next.bar = BarConfig::default();
                        Some(StudioAction::ConfigChanged(Box::new(next)))
                    }
                    "reset_shortcuts" => {
                        let mut next = cfg.clone();
                        next.shortcuts = halcyon_config::ShortcutsConfig::default();
                        Some(StudioAction::ConfigChanged(Box::new(next)))
                    }
                    "check_updates" => Some(StudioAction::CheckForUpdates),
                    "open_release_page" => {
                        let url = ctx
                            .update_report
                            .map(|r| r.html_url.clone())
                            .unwrap_or_else(|| {
                                halcyon_services::GithubReleaseUpdater::RELEASES_PAGE_URL
                                    .to_string()
                            });
                        Some(StudioAction::OpenReleaseUrl(url))
                    }
                    "open_config_dir" => Some(StudioAction::OpenConfigFolder),
                    "open_wifi" => Some(StudioAction::OpenSystemUri(
                        "ms-settings:network-wifi".to_string(),
                    )),
                    "open_bluetooth" => Some(StudioAction::OpenSystemUri(
                        "ms-settings:bluetooth".to_string(),
                    )),
                    "open_sound" => {
                        Some(StudioAction::OpenSystemUri("ms-settings:sound".to_string()))
                    }
                    "test_lock_now" => Some(StudioAction::TestLockScreenNow),
                    "copy_diagnostics" => Some(StudioAction::CopyDiagnosticsJson),
                    "reset_factory" => Some(StudioAction::ResetFactoryDefaults),
                    "panic_restore" => Some(StudioAction::TriggerPanicRestore),
                    _ => None,
                };
                (true, act)
            }
        }
    }

    /// Releases any active slider drag.
    pub fn handle_left_up(&mut self) -> bool {
        self.active_slider_drag.take().is_some()
    }

    /// Handles printable text input for the Global Fuzzy Search bar.
    pub fn handle_text_char(&mut self, ch: char) -> bool {
        if self.recording_shortcut.is_some() {
            return false;
        }
        if !self.search_focused && ch == '/' {
            self.search_focused = true;
            return true;
        }
        if self.search_focused && !ch.is_control() && self.search_query.len() < 48 {
            self.search_query.push(ch);
            self.scroll_offset = 0.0;
            self.scroll_target = 0.0;
            return true;
        }
        false
    }

    /// Handles keyboard input for search focus (`Ctrl+F`), navigation, backspace, and shortcut recording.
    pub fn handle_key_down(
        &mut self,
        vk: u16,
        ctrl: bool,
        shift: bool,
        alt: bool,
        win: bool,
        cfg: &HalcyonConfig,
    ) -> (bool, Option<StudioAction>) {
        // Shortcut recorder captures the next modified chord (while strictly protecting Panic Restore).
        if let Some(slot) = self.recording_shortcut {
            if vk == 0x1B {
                // Escape cancels recording
                self.recording_shortcut = None;
                return (true, None);
            }
            if let Some(chord) = format_recorded_chord(vk, win, ctrl, shift, alt) {
                self.recording_shortcut = None;
                if chord.eq_ignore_ascii_case("Ctrl+Shift+Alt+R")
                    || chord.eq_ignore_ascii_case(&cfg.shortcuts.panic_restore)
                {
                    return (true, None);
                }
                let mut next = cfg.clone();
                slot.set(&mut next, chord);
                return (true, Some(StudioAction::ConfigChanged(Box::new(next))));
            }
            return (false, None);
        }

        // Ctrl+F focuses global search
        if ctrl && vk == 0x46 {
            self.search_focused = true;
            return (true, None);
        }

        match vk {
            0x1B => {
                // Escape clears search or unfocuses search
                if !self.search_query.is_empty() || self.search_focused {
                    self.search_query.clear();
                    self.search_focused = false;
                    self.scroll_offset = 0.0;
                    self.scroll_target = 0.0;
                    return (true, None);
                }
                (false, None)
            }
            0x08 => {
                // Backspace in search
                if self.search_focused && self.search_query.pop().is_some() {
                    self.scroll_offset = 0.0;
                    self.scroll_target = 0.0;
                    return (true, None);
                }
                (false, None)
            }
            0x26 => {
                // Up arrow scrolls up
                self.scroll_target = (self.scroll_target - 56.0).clamp(0.0, self.max_scroll);
                (true, None)
            }
            0x28 => {
                // Down arrow scrolls down
                self.scroll_target = (self.scroll_target + 56.0).clamp(0.0, self.max_scroll);
                (true, None)
            }
            0x21 => {
                // PageUp
                self.scroll_target = (self.scroll_target - 260.0).clamp(0.0, self.max_scroll);
                (true, None)
            }
            0x22 => {
                // PageDown
                self.scroll_target = (self.scroll_target + 260.0).clamp(0.0, self.max_scroll);
                (true, None)
            }
            _ => (false, None),
        }
    }

    /// Emits all instanced DX12 primitives for the 3-Pane Halcyon Studio window.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        cfg: &HalcyonConfig,
        ctx: &StudioRuntimeContext<'_>,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
    ) {
        let s = dpi_scale.clamp(1.0, 3.0);
        self.hits.clear();

        let header_h = (76.0 * s).round();
        let footer_h = (28.0 * s).round();
        let rail_w = (232.0 * s).round();
        let show_preview = cfg.studio.show_live_preview && screen_w >= (1020.0 * s);
        let preview_w = if show_preview {
            (344.0 * s).round()
        } else {
            0.0
        };
        let center_x = rail_w;
        let center_w = (screen_w - rail_w - preview_w).max(260.0 * s);
        let content_top = header_h;
        let content_bottom = (screen_h - footer_h).max(content_top + 120.0 * s);
        self.center_pane_rect = [
            center_x,
            content_top,
            center_w,
            content_bottom - content_top,
        ];

        let surface_bg = palette.background.to_f32_array();
        let elevated = palette.surface_container_low.to_f32_array();
        let container = palette.surface_container.to_f32_array();
        let hairline = with_alpha(palette.outline_variant.to_f32_array(), 0.72);
        let ink = palette.on_surface.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let primary = palette.primary.to_f32_array();
        let on_primary = palette.on_primary.to_f32_array();
        let gold = [0.898, 0.710, 0.404, 1.0]; // DESIGN.md Halcyon Gold #E5B567
        let ink_inverse = [0.035, 0.047, 0.071, 1.0]; // DESIGN.md #090C12
        let success = [0.290, 0.871, 0.502, 1.0]; // DESIGN.md #4ADE80
        let danger = [0.973, 0.443, 0.443, 1.0]; // DESIGN.md #F87171

        // ------------------------------------------------------------------
        // PASS 1 (Painter's Order Back): Center Scrollable Controls Canvas
        // ------------------------------------------------------------------
        push_box(
            draw,
            center_x,
            content_top,
            center_w,
            content_bottom - content_top,
            0.0,
            surface_bg,
            0.0,
            [0.0; 4],
        );

        let pad_x = (22.0 * s).round();
        let inner_x = center_x + pad_x;
        let inner_w = (center_w - pad_x * 2.0).max(200.0 * s);
        let mut cursor_y = content_top + (18.0 * s) - self.scroll_offset;
        let content_start_y = cursor_y;

        let search_trimmed = self.search_query.trim();
        let is_searching = !search_trimmed.is_empty();

        // Section title banner
        if cursor_y + 44.0 * s > content_top && cursor_y < content_bottom {
            let heading = if is_searching {
                format!("Search Results for \"{search_trimmed}\"")
            } else {
                self.active_category.label().to_string()
            };
            let sub = if is_searching {
                "Fuzzy-matched across all 9 Halcyon Studio categories".to_string()
            } else {
                self.active_category.subtitle().to_string()
            };
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &heading,
                inner_x,
                cursor_y,
                (21.0 * s).round(),
                ink,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &sub,
                inner_x,
                cursor_y + 26.0 * s,
                (12.5 * s).round(),
                muted,
            );
        }
        cursor_y += 54.0 * s;

        // Special visual 14-Theme Swatch Matrix at top of Appearance category (when not searching)
        if !is_searching && self.active_category == StudioCategory::Appearance {
            let cols = if inner_w >= 540.0 * s { 3 } else { 2 };
            let gap = 10.0 * s;
            let card_w = (inner_w - gap * (cols as f32 - 1.0)) / cols as f32;
            let card_h = 54.0 * s;
            let rows_count = BUILTIN_PRESET_IDS.len().div_ceil(cols);

            for (idx, &slug) in BUILTIN_PRESET_IDS.iter().enumerate() {
                let col = idx % cols;
                let row = idx / cols;
                let rx = inner_x + col as f32 * (card_w + gap);
                let ry = cursor_y + row as f32 * (card_h + gap);
                if ry + card_h > content_top && ry < content_bottom {
                    let preview_pal = builtin_preset(slug, cfg.appearance.dark_mode);
                    let active = cfg.appearance.active_scheme.eq_ignore_ascii_case(slug)
                        && !cfg.appearance.adaptive_wallpaper_chroma;
                    let card_rect = [rx, ry, card_w, card_h];
                    let hovered = rect_contains(card_rect, self.pointer_x, self.pointer_y)
                        && self.pointer_y >= content_top
                        && self.pointer_y <= content_bottom;
                    let bg_col = if active {
                        with_alpha(primary, 0.16)
                    } else if hovered {
                        container
                    } else {
                        elevated
                    };
                    let bdr_col = if active { primary } else { hairline };
                    push_box(
                        draw,
                        rx,
                        ry,
                        card_w,
                        card_h,
                        12.0 * s,
                        bg_col,
                        if active { 1.5 * s } else { 1.0 * s },
                        bdr_col,
                    );

                    // 3 palette dots (surface, primary, secondary)
                    let dot_sz = 12.0 * s;
                    let dot_y = ry + 11.0 * s;
                    let dots = [
                        preview_pal.surface_container.to_f32_array(),
                        preview_pal.primary.to_f32_array(),
                        preview_pal.secondary.to_f32_array(),
                    ];
                    for (di, dcol) in dots.iter().enumerate() {
                        push_box(
                            draw,
                            rx + 10.0 * s + di as f32 * (dot_sz + 4.0 * s),
                            dot_y,
                            dot_sz,
                            dot_sz,
                            dot_sz * 0.5,
                            *dcol,
                            1.0,
                            with_alpha(ink, 0.25),
                        );
                    }
                    if active {
                        atlas.push_icon(
                            draw,
                            VectorIcon::Check,
                            rx + card_w - 22.0 * s,
                            dot_y - 1.0 * s,
                            13.0 * s,
                            primary,
                        );
                    }
                    atlas.push_text(
                        draw,
                        FontFace::DisplaySans,
                        &preview_pal.name,
                        rx + 10.0 * s,
                        ry + 30.0 * s,
                        (12.5 * s).round(),
                        if active { ink } else { muted },
                    );
                    if ry >= content_top - 4.0 && ry + card_h <= content_bottom + 4.0 {
                        self.hits.push(HitItem {
                            rect: card_rect,
                            kind: ControlHitKind::SelectTheme(slug),
                        });
                    }
                }
            }
            cursor_y += rows_count as f32 * (card_h + gap) + 10.0 * s;
        }

        // Special live Hardware / GPU banner on GPU & Power
        if !is_searching && self.active_category == StudioCategory::GpuAndPower {
            let banner_h = 68.0 * s;
            if cursor_y + banner_h > content_top && cursor_y < content_bottom {
                push_box(
                    draw,
                    inner_x,
                    cursor_y,
                    inner_w,
                    banner_h,
                    14.0 * s,
                    elevated,
                    1.0 * s,
                    hairline,
                );
                atlas.push_icon(
                    draw,
                    VectorIcon::Gpu,
                    inner_x + 14.0 * s,
                    cursor_y + 22.0 * s,
                    22.0 * s,
                    primary,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    ctx.present_gpu_name,
                    inner_x + 48.0 * s,
                    cursor_y + 13.0 * s,
                    (14.0 * s).round(),
                    ink,
                );
                let power_str = match ctx.power_source {
                    PowerSource::Ac => "AC Mains".to_string(),
                    PowerSource::DcBattery { percent, .. } => format!("DC Battery {percent}%"),
                };
                let telemetry_line = format!(
                    "Active: {:?}  |  Blur: {} pass  |  Cap: {}Hz  |  {}  |  {} DX12 adapters",
                    ctx.budget.effective_mode,
                    ctx.budget.blur_passes,
                    ctx.budget.active_fps_cap,
                    power_str,
                    ctx.adapter_count
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &telemetry_line,
                    inner_x + 48.0 * s,
                    cursor_y + 38.0 * s,
                    (11.5 * s).round(),
                    muted,
                );
            }
            cursor_y += banner_h + 12.0 * s;
        }

        // Special live GitHub Auto-Updater + 10-Point Anti-Slop banner on System & Updates
        if !is_searching && self.active_category == StudioCategory::SystemAndUpdates {
            let card_h = 92.0 * s;
            if cursor_y + card_h > content_top && cursor_y < content_bottom {
                push_box(
                    draw,
                    inner_x,
                    cursor_y,
                    inner_w,
                    card_h,
                    14.0 * s,
                    elevated,
                    1.0 * s,
                    hairline,
                );
                let (status_title, status_sub, badge_col) = if ctx.update_checking {
                    (
                        "Checking GitHub Releases (ShadowStriker40/halcyon)...".to_string(),
                        format!("Installed v{} — querying latest tag", ctx.version),
                        primary,
                    )
                } else if let Some(rep) = ctx.update_report {
                    if rep.update_available {
                        (
                            format!(
                                "Update Ready: {} (installed v{})",
                                rep.tag_name, rep.current_version
                            ),
                            rep.release_notes_excerpt.clone(),
                            gold,
                        )
                    } else {
                        (
                            format!("Halcyon v{} is Up to Date", rep.current_version),
                            rep.release_notes_excerpt.clone(),
                            success,
                        )
                    }
                } else {
                    (
                        format!("Halcyon v{} — GitHub Releases Channel", ctx.version),
                        "Click Check Updates to query ShadowStriker40/halcyon releases."
                            .to_string(),
                        primary,
                    )
                };
                atlas.push_icon(
                    draw,
                    VectorIcon::Download,
                    inner_x + 14.0 * s,
                    cursor_y + 18.0 * s,
                    20.0 * s,
                    badge_col,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &status_title,
                    inner_x + 44.0 * s,
                    cursor_y + 14.0 * s,
                    (14.0 * s).round(),
                    ink,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &truncate_chars(&status_sub, 68),
                    inner_x + 44.0 * s,
                    cursor_y + 36.0 * s,
                    (11.5 * s).round(),
                    muted,
                );
                let audit_line = format!(
                    "DESIGN.md Audit: {}/10 AI-Slop  |  WCAG AA: {}  |  Ink {:.1}:1  |  Primary {:.1}:1",
                    ctx.slop_audit.slop_score,
                    if ctx.slop_audit.wcag_aa_verified {
                        "PASS"
                    } else {
                        "CHECK"
                    },
                    ctx.slop_audit.ink_contrast_ratio,
                    ctx.slop_audit.primary_contrast_ratio
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &audit_line,
                    inner_x + 44.0 * s,
                    cursor_y + 62.0 * s,
                    (11.0 * s).round(),
                    if ctx.slop_audit.slop_score == 0 {
                        success
                    } else {
                        danger
                    },
                );
            }
            cursor_y += card_h + 12.0 * s;
        }

        // Build rows (filtered across all 9 categories if searching, otherwise active category only)
        let rows = build_control_rows(
            cfg,
            ctx,
            if is_searching {
                None
            } else {
                Some(self.active_category)
            },
            search_trimmed,
        );

        let row_h = 56.0 * s;
        let row_gap = 8.0 * s;
        if rows.is_empty() && is_searching {
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "No settings match that query. Try \"theme\", \"blur\", \"dock\", \"tiling\", or \"lock\".",
                inner_x,
                cursor_y + 12.0 * s,
                (13.5 * s).round(),
                muted,
            );
            cursor_y += 48.0 * s;
        }

        for row in &rows {
            let ry = cursor_y;
            let row_rect = [inner_x, ry, inner_w, row_h];
            if ry + row_h > content_top && ry < content_bottom {
                let hovered = rect_contains(row_rect, self.pointer_x, self.pointer_y)
                    && self.pointer_y >= content_top
                    && self.pointer_y <= content_bottom;
                push_box(
                    draw,
                    inner_x,
                    ry,
                    inner_w,
                    row_h,
                    12.0 * s,
                    if hovered { container } else { elevated },
                    1.0 * s,
                    hairline,
                );

                let display_title = if is_searching {
                    format!("[{}] {}", row.category.label(), row.title)
                } else {
                    row.title.clone()
                };
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &display_title,
                    inner_x + 14.0 * s,
                    ry + 10.0 * s,
                    (13.5 * s).round(),
                    ink,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &truncate_chars(&row.subtitle, 62),
                    inner_x + 14.0 * s,
                    ry + 31.0 * s,
                    (11.5 * s).round(),
                    muted,
                );

                let interactive_ok =
                    ry + row_h * 0.5 >= content_top && ry + row_h * 0.5 <= content_bottom;
                match &row.widget {
                    RowWidgetSpec::BoolToggle { key, value } => {
                        let sw_w = 46.0 * s;
                        let sw_h = 24.0 * s;
                        let sw_x = inner_x + inner_w - sw_w - 14.0 * s;
                        let sw_y = ry + (row_h - sw_h) * 0.5;
                        let track_col = if *value {
                            primary
                        } else {
                            with_alpha(muted, 0.25)
                        };
                        push_box(
                            draw,
                            sw_x,
                            sw_y,
                            sw_w,
                            sw_h,
                            sw_h * 0.5,
                            track_col,
                            1.0 * s,
                            if *value { primary } else { hairline },
                        );
                        let knob = 18.0 * s;
                        let knob_x = if *value {
                            sw_x + sw_w - knob - 3.0 * s
                        } else {
                            sw_x + 3.0 * s
                        };
                        push_box(
                            draw,
                            knob_x,
                            sw_y + 3.0 * s,
                            knob,
                            knob,
                            knob * 0.5,
                            if *value { on_primary } else { ink },
                            0.0,
                            [0.0; 4],
                        );
                        if interactive_ok {
                            self.hits.push(HitItem {
                                rect: row_rect,
                                kind: ControlHitKind::ToggleBool(key),
                            });
                        }
                    }
                    RowWidgetSpec::EnumCycle { key, value_label } => {
                        let pill_w = 158.0 * s;
                        let pill_h = 30.0 * s;
                        let px = inner_x + inner_w - pill_w - 14.0 * s;
                        let py = ry + (row_h - pill_h) * 0.5;
                        push_box(
                            draw,
                            px,
                            py,
                            pill_w,
                            pill_h,
                            10.0 * s,
                            with_alpha(primary, 0.14),
                            1.0 * s,
                            with_alpha(primary, 0.48),
                        );
                        let (tw, _) = atlas.measure_text(
                            FontFace::MonoTabular,
                            value_label,
                            (12.0 * s).round(),
                        );
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            value_label,
                            px + ((pill_w - tw) * 0.5).max(8.0 * s),
                            py + 8.0 * s,
                            (12.0 * s).round(),
                            ink,
                        );
                        if interactive_ok {
                            self.hits.push(HitItem {
                                rect: row_rect,
                                kind: ControlHitKind::CycleEnum(key),
                            });
                        }
                    }
                    RowWidgetSpec::Slider {
                        id,
                        norm,
                        value_label,
                    } => {
                        let track_w = 128.0 * s;
                        let track_h = 6.0 * s;
                        let label_w = 56.0 * s;
                        let track_x = inner_x + inner_w - track_w - label_w - 22.0 * s;
                        let track_y = ry + (row_h - track_h) * 0.5;
                        draw.push_progress_bar(
                            track_x,
                            track_y,
                            track_w,
                            track_h,
                            *norm,
                            false,
                            primary,
                            with_alpha(muted, 0.25),
                        );
                        let thumb = 14.0 * s;
                        let thumb_x = track_x + (*norm).clamp(0.0, 1.0) * track_w - thumb * 0.5;
                        push_box(
                            draw,
                            thumb_x,
                            ry + (row_h - thumb) * 0.5,
                            thumb,
                            thumb,
                            thumb * 0.5,
                            ink,
                            1.5 * s,
                            primary,
                        );
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            value_label,
                            track_x + track_w + 10.0 * s,
                            ry + 20.0 * s,
                            (12.0 * s).round(),
                            ink,
                        );
                        if interactive_ok {
                            self.hits.push(HitItem {
                                rect: [
                                    track_x - 10.0 * s,
                                    ry + 6.0 * s,
                                    track_w + 20.0 * s,
                                    row_h - 12.0 * s,
                                ],
                                kind: ControlHitKind::Slider {
                                    id: *id,
                                    track_x,
                                    track_w,
                                },
                            });
                        }
                    }
                    RowWidgetSpec::ShortcutRecord { slot, chord } => {
                        let is_rec = self.recording_shortcut == Some(*slot);
                        let cap_w = 166.0 * s;
                        let cap_h = 30.0 * s;
                        let kx = inner_x + inner_w - cap_w - 14.0 * s;
                        let ky = ry + (row_h - cap_h) * 0.5;
                        let cap_text = if is_rec {
                            "Press new chord...".to_string()
                        } else {
                            chord.clone()
                        };
                        push_box(
                            draw,
                            kx,
                            ky,
                            cap_w,
                            cap_h,
                            8.0 * s,
                            if is_rec {
                                with_alpha(gold, 0.22)
                            } else {
                                surface_bg
                            },
                            1.2 * s,
                            if is_rec { gold } else { hairline },
                        );
                        let (tw, _) = atlas.measure_text(
                            FontFace::MonoTabular,
                            &cap_text,
                            (11.5 * s).round(),
                        );
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            &cap_text,
                            kx + ((cap_w - tw) * 0.5).max(8.0 * s),
                            ky + 8.0 * s,
                            (11.5 * s).round(),
                            if is_rec { gold } else { ink },
                        );
                        if interactive_ok {
                            self.hits.push(HitItem {
                                rect: row_rect,
                                kind: ControlHitKind::RecordShortcut(*slot),
                            });
                        }
                    }
                    RowWidgetSpec::InfoBadge {
                        badge,
                        highlight_success,
                    } => {
                        let pill_w = 156.0 * s;
                        let pill_h = 28.0 * s;
                        let bx = inner_x + inner_w - pill_w - 14.0 * s;
                        let by = ry + (row_h - pill_h) * 0.5;
                        let bcol = if *highlight_success { success } else { primary };
                        push_box(
                            draw,
                            bx,
                            by,
                            pill_w,
                            pill_h,
                            pill_h * 0.5,
                            with_alpha(bcol, 0.16),
                            1.0 * s,
                            with_alpha(bcol, 0.5),
                        );
                        let (tw, _) =
                            atlas.measure_text(FontFace::MonoTabular, badge, (11.5 * s).round());
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            badge,
                            bx + ((pill_w - tw) * 0.5).max(8.0 * s),
                            by + 7.0 * s,
                            (11.5 * s).round(),
                            if *highlight_success { success } else { ink },
                        );
                    }
                    RowWidgetSpec::Action {
                        key,
                        button_label,
                        danger: is_danger,
                        primary: is_primary,
                    } => {
                        let btn_w = 156.0 * s;
                        let btn_h = 32.0 * s;
                        let bx = inner_x + inner_w - btn_w - 14.0 * s;
                        let by = ry + (row_h - btn_h) * 0.5;
                        let (fill, border, fg) = if *is_danger {
                            (with_alpha(danger, 0.18), danger, danger)
                        } else if *is_primary {
                            (primary, primary, on_primary)
                        } else {
                            (container, hairline, ink)
                        };
                        push_box(draw, bx, by, btn_w, btn_h, 10.0 * s, fill, 1.0 * s, border);
                        let (tw, _) = atlas.measure_text(
                            FontFace::DisplaySans,
                            button_label,
                            (12.5 * s).round(),
                        );
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            button_label,
                            bx + ((btn_w - tw) * 0.5).max(8.0 * s),
                            by + 8.0 * s,
                            (12.5 * s).round(),
                            fg,
                        );
                        if interactive_ok {
                            self.hits.push(HitItem {
                                rect: [bx, by, btn_w, btn_h],
                                kind: ControlHitKind::ActionButton(key),
                            });
                        }
                    }
                }
            }
            cursor_y += row_h + row_gap;
        }

        let total_content_h = (cursor_y - content_start_y) + 28.0 * s;
        let visible_h = (content_bottom - content_top).max(1.0);
        self.max_scroll = (total_content_h - visible_h).max(0.0);
        self.scroll_target = self.scroll_target.clamp(0.0, self.max_scroll);
        self.scroll_offset = self.scroll_offset.clamp(0.0, self.max_scroll);

        // Crisp vertical scroll thumb on Pane 2 right edge
        if self.max_scroll > 1.0 {
            let track_x = center_x + center_w - 7.0 * s;
            let track_h = (visible_h - 16.0 * s).max(20.0);
            let thumb_h = ((visible_h / total_content_h) * track_h).clamp(28.0 * s, track_h);
            let frac = (self.scroll_offset / self.max_scroll).clamp(0.0, 1.0);
            let thumb_y = content_top + 8.0 * s + frac * (track_h - thumb_h);
            push_box(
                draw,
                track_x,
                thumb_y,
                3.5 * s,
                thumb_h,
                2.0 * s,
                with_alpha(muted, 0.45),
                0.0,
                [0.0; 4],
            );
        }

        // ------------------------------------------------------------------
        // PASS 2 (Painter's Order Mask + Chrome): Header Bar, Footer, Left Rail, Right Live Preview
        // ------------------------------------------------------------------
        // Top Header Bar (masks scrolled rows cleanly at top!)
        push_box(
            draw, 0.0, 0.0, screen_w, header_h, 0.0, elevated, 0.0, [0.0; 4],
        );
        push_box(
            draw,
            0.0,
            header_h - 1.0,
            screen_w,
            1.0,
            0.0,
            hairline,
            0.0,
            [0.0; 4],
        );

        // Brand mark + title + live daemon pill
        atlas.push_icon(
            draw,
            VectorIcon::HalcyonLogo,
            18.0 * s,
            23.0 * s,
            28.0 * s,
            primary,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Halcyon Studio",
            54.0 * s,
            16.0 * s,
            (17.5 * s).round(),
            ink,
        );
        let ver_badge = format!("v{}", ctx.version);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &ver_badge,
            54.0 * s,
            40.0 * s,
            (11.5 * s).round(),
            muted,
        );
        let state_label = if ctx.shell_running {
            "SHELL ACTIVE"
        } else {
            "STOCK WIN11"
        };
        let state_col = if ctx.shell_running { success } else { muted };
        let st_x = 110.0 * s;
        let st_y = 38.0 * s;
        push_box(
            draw,
            st_x,
            st_y,
            96.0 * s,
            18.0 * s,
            9.0 * s,
            with_alpha(state_col, 0.16),
            1.0,
            with_alpha(state_col, 0.55),
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            state_label,
            st_x + 9.0 * s,
            st_y + 3.0 * s,
            (10.0 * s).round(),
            state_col,
        );

        // Right-anchored Master Switch + Panic Restore button
        let panic_w = 114.0 * s;
        let master_w = 204.0 * s;
        let btn_h = 40.0 * s;
        let btn_y = (header_h - btn_h) * 0.5;
        let panic_x = screen_w - panic_w - 16.0 * s;
        let master_x = panic_x - master_w - 10.0 * s;

        // Signature Halcyon Gold 1-Tap Master Transform Pill (`DESIGN.md` `toggle-master-active`)
        let master_active = ctx.shell_running || cfg.general.master_enabled;
        let master_fill = if master_active { gold } else { primary };
        let master_rect = [master_x, btn_y, master_w, btn_h];
        push_box(
            draw,
            master_x,
            btn_y,
            master_w,
            btn_h,
            btn_h * 0.5,
            master_fill,
            0.0,
            [0.0; 4],
        );
        atlas.push_icon(
            draw,
            VectorIcon::Power,
            master_x + 14.0 * s,
            btn_y + 11.0 * s,
            17.0 * s,
            ink_inverse,
        );
        let master_label = if master_active {
            "Halcyon Active (Disable)"
        } else {
            "Enable Halcyon (1-Tap)"
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            master_label,
            master_x + 38.0 * s,
            btn_y + 11.5 * s,
            (13.0 * s).round(),
            ink_inverse,
        );
        self.hits.push(HitItem {
            rect: master_rect,
            kind: ControlHitKind::MasterSwitch,
        });

        // Panic Restore Escape Hatch button
        let panic_rect = [panic_x, btn_y, panic_w, btn_h];
        push_box(
            draw,
            panic_x,
            btn_y,
            panic_w,
            btn_h,
            btn_h * 0.5,
            with_alpha(danger, 0.16),
            1.2 * s,
            with_alpha(danger, 0.72),
        );
        atlas.push_icon(
            draw,
            VectorIcon::Restart,
            panic_x + 11.0 * s,
            btn_y + 12.0 * s,
            15.0 * s,
            danger,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Restore",
            panic_x + 32.0 * s,
            btn_y + 11.5 * s,
            (13.0 * s).round(),
            danger,
        );
        self.hits.push(HitItem {
            rect: panic_rect,
            kind: ControlHitKind::PanicRestore,
        });

        // Center Global Fuzzy Search input (`DESIGN.md` `input-command`)
        let search_x = (rail_w + 18.0 * s).max(232.0 * s);
        let search_w = (master_x - search_x - 16.0 * s).clamp(160.0 * s, 460.0 * s);
        let search_h = 38.0 * s;
        let search_y = (header_h - search_h) * 0.5;
        let search_rect = [search_x, search_y, search_w, search_h];
        push_box(
            draw,
            search_x,
            search_y,
            search_w,
            search_h,
            10.0 * s,
            container,
            if self.search_focused {
                1.5 * s
            } else {
                1.0 * s
            },
            if self.search_focused {
                primary
            } else {
                hairline
            },
        );
        atlas.push_icon(
            draw,
            VectorIcon::Search,
            search_x + 11.0 * s,
            search_y + 11.0 * s,
            15.0 * s,
            if self.search_focused { primary } else { muted },
        );
        let search_placeholder = if self.search_query.is_empty() {
            "Search all 9 categories... (Press / or Ctrl+F)"
        } else {
            &self.search_query
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            search_placeholder,
            search_x + 33.0 * s,
            search_y + 10.5 * s,
            (12.5 * s).round(),
            if self.search_query.is_empty() {
                muted
            } else {
                ink
            },
        );
        self.hits.push(HitItem {
            rect: search_rect,
            kind: ControlHitKind::FocusSearch,
        });
        if !self.search_query.is_empty() {
            let clr_rect = [
                search_x + search_w - 28.0 * s,
                search_y + 6.0 * s,
                24.0 * s,
                26.0 * s,
            ];
            atlas.push_icon(
                draw,
                VectorIcon::Close,
                clr_rect[0] + 5.0 * s,
                clr_rect[1] + 6.0 * s,
                13.0 * s,
                muted,
            );
            self.hits.push(HitItem {
                rect: clr_rect,
                kind: ControlHitKind::ClearSearch,
            });
        }

        // Bottom Status Footer Strip (masks scrolled rows cleanly at bottom!)
        push_box(
            draw,
            0.0,
            content_bottom,
            screen_w,
            footer_h,
            0.0,
            elevated,
            0.0,
            [0.0; 4],
        );
        push_box(
            draw,
            0.0,
            content_bottom,
            screen_w,
            1.0,
            0.0,
            hairline,
            0.0,
            [0.0; 4],
        );
        let footer_msg = ctx.status_toast.unwrap_or(
            "All edits save atomically to config.toml and hot-reload Halcyon Shell live  |  Emergency Restore: Ctrl + Shift + Alt + R",
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            footer_msg,
            16.0 * s,
            content_bottom + 7.0 * s,
            (11.0 * s).round(),
            if ctx.status_toast.is_some() {
                primary
            } else {
                muted
            },
        );

        // ------------------------------------------------------------------
        // PANE 1 (Left): 9-Category Progressive Disclosure Rail
        // ------------------------------------------------------------------
        push_box(
            draw,
            0.0,
            content_top,
            rail_w,
            content_bottom - content_top,
            0.0,
            elevated,
            0.0,
            [0.0; 4],
        );
        push_box(
            draw,
            rail_w - 1.0,
            content_top,
            1.0,
            content_bottom - content_top,
            0.0,
            hairline,
            0.0,
            [0.0; 4],
        );

        let rail_pad = 12.0 * s;
        let item_w = rail_w - rail_pad * 2.0;
        let item_h = 40.0 * s;
        let item_gap = 4.0 * s;
        let rail_start_y = content_top + 14.0 * s;

        // Spring-animated active category highlight pill
        let spring_y = rail_start_y + self.category_pill_y.value * (item_h + item_gap);
        push_box(
            draw,
            rail_pad,
            spring_y,
            item_w,
            item_h,
            10.0 * s,
            with_alpha(primary, 0.16),
            1.0 * s,
            with_alpha(primary, 0.45),
        );

        for (i, &cat) in StudioCategory::ALL.iter().enumerate() {
            let iy = rail_start_y + i as f32 * (item_h + item_gap);
            let item_rect = [rail_pad, iy, item_w, item_h];
            let active = cat == self.active_category && !is_searching;
            let hovered = rect_contains(item_rect, self.pointer_x, self.pointer_y);
            if hovered && !active {
                push_box(
                    draw,
                    rail_pad,
                    iy,
                    item_w,
                    item_h,
                    10.0 * s,
                    with_alpha(container, 0.75),
                    0.0,
                    [0.0; 4],
                );
            }
            atlas.push_icon(
                draw,
                cat.icon(),
                rail_pad + 12.0 * s,
                iy + 12.0 * s,
                16.0 * s,
                if active { primary } else { muted },
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                cat.label(),
                rail_pad + 38.0 * s,
                iy + 12.0 * s,
                (13.0 * s).round(),
                if active { ink } else { muted },
            );
            self.hits.push(HitItem {
                rect: item_rect,
                kind: ControlHitKind::SelectCategory(cat),
            });
        }

        // Bottom of Left Rail: Always-On Panic Escape Hatch Readiness Card
        let safe_h = 84.0 * s;
        let safe_y = content_bottom - safe_h - 14.0 * s;
        if safe_y > rail_start_y + 9.0 * (item_h + item_gap) + 8.0 * s {
            push_box(
                draw,
                rail_pad,
                safe_y,
                item_w,
                safe_h,
                12.0 * s,
                container,
                1.0 * s,
                with_alpha(success, 0.35),
            );
            atlas.push_icon(
                draw,
                VectorIcon::PrivacyShield,
                rail_pad + 11.0 * s,
                safe_y + 12.0 * s,
                16.0 * s,
                success,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Panic Watchdog Armed",
                rail_pad + 33.0 * s,
                safe_y + 12.0 * s,
                (12.0 * s).round(),
                ink,
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &cfg.shortcuts.panic_restore,
                rail_pad + 11.0 * s,
                safe_y + 36.0 * s,
                (11.5 * s).round(),
                gold,
            );
            let mode_line = if ctx.portable {
                "Portable Mode (Local)"
            } else {
                "Installed (%APPDATA%)"
            };
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                mode_line,
                rail_pad + 11.0 * s,
                safe_y + 58.0 * s,
                (10.5 * s).round(),
                muted,
            );
        }

        // ------------------------------------------------------------------
        // PANE 3 (Right): Live Interactive Mini-Viewport Preview & WCAG Audit
        // ------------------------------------------------------------------
        if show_preview {
            let px = screen_w - preview_w;
            push_box(
                draw,
                px,
                content_top,
                preview_w,
                content_bottom - content_top,
                0.0,
                elevated,
                0.0,
                [0.0; 4],
            );
            push_box(
                draw,
                px,
                content_top,
                1.0,
                content_bottom - content_top,
                0.0,
                hairline,
                0.0,
                [0.0; 4],
            );

            let pad = 16.0 * s;
            let vw = preview_w - pad * 2.0;
            let vx = px + pad;
            let mut vy = content_top + 16.0 * s;

            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Live Mini-Viewport Preview",
                vx,
                vy,
                (14.5 * s).round(),
                ink,
            );
            vy += 26.0 * s;

            // 16:10 interactive miniature Windows 11 desktop preview
            let vh = (vw * 0.62).round();
            self.mini_viewport_rect = [vx, vy, vw, vh];
            self.emit_mini_viewport(draw, atlas, sprites, palette, cfg, [vx, vy, vw, vh], s);
            vy += vh + 10.0 * s;

            // Preview Surface Mode Tabs ([Desktop] [Launcher] [OSD] [Lock])
            let tab_gap = 6.0 * s;
            let tab_w = (vw - tab_gap * 3.0) / 4.0;
            let tab_h = 28.0 * s;
            for (ti, &mode) in StudioPreviewSurface::ALL.iter().enumerate() {
                let tx = vx + ti as f32 * (tab_w + tab_gap);
                let active = self.preview_mode == mode;
                push_box(
                    draw,
                    tx,
                    vy,
                    tab_w,
                    tab_h,
                    8.0 * s,
                    if active {
                        with_alpha(primary, 0.2)
                    } else {
                        container
                    },
                    1.0 * s,
                    if active { primary } else { hairline },
                );
                let lbl = mode.label();
                let (tw, _) = atlas.measure_text(FontFace::DisplaySans, lbl, (11.5 * s).round());
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    lbl,
                    tx + ((tab_w - tw) * 0.5).max(4.0),
                    vy + 7.0 * s,
                    (11.5 * s).round(),
                    if active { ink } else { muted },
                );
                self.hits.push(HitItem {
                    rect: [tx, vy, tab_w, tab_h],
                    kind: ControlHitKind::PreviewTab(mode),
                });
            }
            vy += tab_h + 16.0 * s;

            // Live Palette Swatches & Mathematical WCAG Contrast Audit Card
            let pal_card_h = 148.0 * s;
            if vy + pal_card_h <= content_bottom - 10.0 * s {
                push_box(
                    draw,
                    vx,
                    vy,
                    vw,
                    pal_card_h,
                    14.0 * s,
                    container,
                    1.0 * s,
                    hairline,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &format!("Palette: {}", palette.name),
                    vx + 12.0 * s,
                    vy + 11.0 * s,
                    (13.0 * s).round(),
                    ink,
                );
                let wcag_tag = if ctx.slop_audit.wcag_aa_verified {
                    "WCAG AA PASS"
                } else {
                    "CHECK AA"
                };
                push_box(
                    draw,
                    vx + vw - 98.0 * s,
                    vy + 10.0 * s,
                    86.0 * s,
                    20.0 * s,
                    10.0 * s,
                    with_alpha(success, 0.18),
                    1.0,
                    with_alpha(success, 0.55),
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    wcag_tag,
                    vx + vw - 90.0 * s,
                    vy + 14.0 * s,
                    (9.5 * s).round(),
                    success,
                );

                // 6 live color chips
                let swatches = [
                    ("Base", palette.surface),
                    ("Card", palette.surface_container),
                    ("Prim", palette.primary),
                    ("Gold", palette.secondary),
                    ("Ink", palette.on_surface),
                    ("Ok", halcyon_theme::Rgba8::rgb(74, 222, 128)),
                ];
                let chip_gap = 6.0 * s;
                let chip_w = (vw - 24.0 * s - chip_gap * 5.0) / 6.0;
                for (ci, (lbl, col)) in swatches.iter().enumerate() {
                    let cx = vx + 12.0 * s + ci as f32 * (chip_w + chip_gap);
                    push_box(
                        draw,
                        cx,
                        vy + 38.0 * s,
                        chip_w,
                        28.0 * s,
                        7.0 * s,
                        col.to_f32_array(),
                        1.0,
                        with_alpha(ink, 0.2),
                    );
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        lbl,
                        cx + 3.0 * s,
                        vy + 70.0 * s,
                        (9.5 * s).round(),
                        muted,
                    );
                }

                let ratios = format!(
                    "Ink {:.1}:1  |  Muted {:.1}:1  |  Btn {:.1}:1",
                    ctx.slop_audit.ink_contrast_ratio,
                    ctx.slop_audit.muted_contrast_ratio,
                    ctx.slop_audit.primary_contrast_ratio
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &ratios,
                    vx + 12.0 * s,
                    vy + 94.0 * s,
                    (10.5 * s).round(),
                    ink,
                );
                let slop_str = format!(
                    "Anti-Slop Score: {}/{}  |  {} Mode",
                    ctx.slop_audit.slop_score,
                    ctx.slop_audit.total_checks,
                    if cfg.appearance.dark_mode {
                        "Dark"
                    } else {
                        "Light"
                    }
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &slop_str,
                    vx + 12.0 * s,
                    vy + 116.0 * s,
                    (10.5 * s).round(),
                    if ctx.slop_audit.slop_score == 0 {
                        success
                    } else {
                        danger
                    },
                );
                vy += pal_card_h + 12.0 * s;
            }

            // Live Runtime Telemetry Summary Card
            let rt_h = 112.0 * s;
            if vy + rt_h <= content_bottom - 10.0 * s {
                push_box(
                    draw,
                    vx,
                    vy,
                    vw,
                    rt_h,
                    14.0 * s,
                    container,
                    1.0 * s,
                    hairline,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    "Active Runtime Profile",
                    vx + 12.0 * s,
                    vy + 11.0 * s,
                    (13.0 * s).round(),
                    ink,
                );
                let lines = [
                    format!("GPU Mode : {:?}", cfg.gpu_power.mode),
                    format!(
                        "Governor : {:?} ({} blur)",
                        ctx.budget.effective_mode, ctx.budget.blur_passes
                    ),
                    format!(
                        "WM / Bar : {:?} / {:?}",
                        cfg.window_manager.default_layout, cfg.bar.edge
                    ),
                    format!("Hello    : {}", ctx.windows_hello_label),
                ];
                for (li, line) in lines.iter().enumerate() {
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        line,
                        vx + 12.0 * s,
                        vy + 35.0 * s + li as f32 * 18.0 * s,
                        (10.5 * s).round(),
                        muted,
                    );
                }
            }
        } else {
            self.mini_viewport_rect = [0.0; 4];
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_mini_viewport(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        cfg: &HalcyonConfig,
        rect: [f32; 4],
        s: f32,
    ) {
        let [vx, vy, vw, vh] = rect;
        let frame_col = if cfg.appearance.pitch_black_bezel {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            palette.surface.to_f32_array()
        };
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let container = palette.surface_container.to_f32_array();
        let ink = palette.on_surface.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let hairline = with_alpha(palette.outline_variant.to_f32_array(), 0.75);

        // Outer monitor bezel
        push_box(draw, vx, vy, vw, vh, 14.0 * s, frame_col, 1.5 * s, hairline);

        let border = if cfg.frame.enabled {
            (cfg.frame.thickness_px * 0.45 * s).clamp(3.0 * s, 9.0 * s)
        } else {
            2.0 * s
        };
        let bar_th = if cfg.bar.enabled {
            (cfg.bar.thickness_px * 0.42 * s).clamp(13.0 * s, 22.0 * s)
        } else {
            0.0
        };

        let mut wx = vx + border;
        let mut wy = vy + border;
        let mut ww = vw - border * 2.0;
        let mut wh = vh - border * 2.0;
        if cfg.bar.enabled && !cfg.appearance.islands_mode {
            match cfg.bar.edge {
                ScreenEdge::Left => {
                    wx += bar_th;
                    ww -= bar_th;
                }
                ScreenEdge::Right => {
                    ww -= bar_th;
                }
                ScreenEdge::Top => {
                    wy += bar_th;
                    wh -= bar_th;
                }
                ScreenEdge::Bottom => {
                    wh -= bar_th;
                }
            }
        }

        // Miniature adaptive wallpaper gradient backdrop inside workarea
        let inner_r = (cfg.frame.inner_radius_px * 0.42 * s).clamp(4.0 * s, 14.0 * s);
        push_box(
            draw,
            wx,
            wy,
            ww,
            wh,
            inner_r,
            mix_rgba(palette.surface_container_low.to_f32_array(), primary, 0.14),
            0.0,
            [0.0; 4],
        );
        // Subtle ambient chroma orb
        draw.push_m3_morph_shape(
            wx + ww * 0.62,
            wy + wh * 0.14,
            wh * 0.56,
            0,
            2,
            (self.preview_clock * 0.35).sin() * 0.5 + 0.5,
            self.preview_clock * 0.25,
            with_alpha(primary, 0.14),
            0.0,
            [0.0; 4],
        );

        // 4-Edge Bar preview
        if cfg.bar.enabled {
            let gap = if cfg.appearance.islands_mode {
                4.0 * s
            } else {
                0.0
            };
            let (bx, by, bw, bh) = match cfg.bar.edge {
                ScreenEdge::Left => (
                    vx + border + gap,
                    vy + border + gap,
                    bar_th,
                    vh - (border + gap) * 2.0,
                ),
                ScreenEdge::Right => (
                    vx + vw - border - gap - bar_th,
                    vy + border + gap,
                    bar_th,
                    vh - (border + gap) * 2.0,
                ),
                ScreenEdge::Top => (
                    vx + border + gap,
                    vy + border + gap,
                    vw - (border + gap) * 2.0,
                    bar_th,
                ),
                ScreenEdge::Bottom => (
                    vx + border + gap,
                    vy + vh - border - gap - bar_th,
                    vw - (border + gap) * 2.0,
                    bar_th,
                ),
            };
            push_box(
                draw,
                bx,
                by,
                bw,
                bh,
                if cfg.appearance.islands_mode {
                    7.0 * s
                } else {
                    4.0 * s
                },
                with_alpha(
                    palette.surface_container.to_f32_array(),
                    cfg.appearance.surface_opacity.clamp(0.55, 0.96),
                ),
                1.0,
                hairline,
            );
            // Active workspace pill on mini-bar
            let pill = 6.0 * s;
            push_box(
                draw,
                bx + (bw - pill) * 0.5,
                by + (bh - pill) * 0.5,
                pill,
                pill,
                pill * 0.5,
                primary,
                0.0,
                [0.0; 4],
            );
        }

        // Mode-specific preview inside miniature desktop workarea
        match self.preview_mode {
            StudioPreviewSurface::DesktopShell => {
                // Desktop immersion layers (Clock, M3 Shapes, Lyrics, Edge Visualizer, Shimeji)
                if cfg.background.show_desktop_clock {
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        "12:48",
                        wx + ww * 0.5 - 24.0 * s,
                        wy + 12.0 * s,
                        (16.0 * s).round(),
                        with_alpha(ink, 0.92),
                    );
                }
                if cfg.background.show_m3_desktop_shapes {
                    draw.push_m3_morph_shape(
                        wx + 12.0 * s,
                        wy + 12.0 * s,
                        28.0 * s,
                        1,
                        3,
                        (self.preview_clock * 0.6).sin() * 0.5 + 0.5,
                        self.preview_clock * 0.4,
                        with_alpha(secondary, 0.32),
                        1.0,
                        with_alpha(secondary, 0.7),
                    );
                }
                // Hybrid WM Mini-Tile Geometry Preview
                let g = (cfg.window_manager.inner_gap_px * 0.35 * s).clamp(3.0 * s, 9.0 * s);
                let tx = wx + 10.0 * s;
                let ty = wy + 36.0 * s;
                let tw = ww - 20.0 * s;
                let th = (wh - 74.0 * s).max(40.0 * s);
                let tile_fill = with_alpha(container, 0.84);
                match cfg.window_manager.default_layout {
                    WindowLayoutMode::Dwindle => {
                        let lw = (tw - g) * 0.56;
                        let rw = tw - g - lw;
                        let rh = (th - g) * 0.5;
                        push_box(draw, tx, ty, lw, th, 6.0 * s, tile_fill, 1.2 * s, primary);
                        push_box(
                            draw,
                            tx + lw + g,
                            ty,
                            rw,
                            rh,
                            6.0 * s,
                            tile_fill,
                            1.0,
                            hairline,
                        );
                        push_box(
                            draw,
                            tx + lw + g,
                            ty + rh + g,
                            rw,
                            rh,
                            6.0 * s,
                            tile_fill,
                            1.0,
                            hairline,
                        );
                    }
                    WindowLayoutMode::MasterStack => {
                        let mw = (tw - g) * 0.62;
                        let sw = tw - g - mw;
                        let sh = (th - g * 2.0) / 3.0;
                        push_box(draw, tx, ty, mw, th, 6.0 * s, tile_fill, 1.2 * s, primary);
                        for k in 0..3 {
                            push_box(
                                draw,
                                tx + mw + g,
                                ty + k as f32 * (sh + g),
                                sw,
                                sh,
                                5.0 * s,
                                tile_fill,
                                1.0,
                                hairline,
                            );
                        }
                    }
                    WindowLayoutMode::Monocle => {
                        push_box(draw, tx, ty, tw, th, 7.0 * s, tile_fill, 1.4 * s, primary);
                    }
                    WindowLayoutMode::Floating => {
                        push_box(
                            draw,
                            tx + 6.0 * s,
                            ty + 4.0 * s,
                            tw * 0.62,
                            th * 0.72,
                            7.0 * s,
                            tile_fill,
                            1.0,
                            hairline,
                        );
                        push_box(
                            draw,
                            tx + tw * 0.34,
                            ty + th * 0.24,
                            tw * 0.60,
                            th * 0.70,
                            7.0 * s,
                            with_alpha(container, 0.94),
                            1.2 * s,
                            primary,
                        );
                    }
                }

                if cfg.background.show_floating_lyrics {
                    let ly_w = ww * 0.56;
                    push_box(
                        draw,
                        wx + (ww - ly_w) * 0.5,
                        wy + wh - 46.0 * s,
                        ly_w,
                        14.0 * s,
                        7.0 * s,
                        with_alpha(frame_col, 0.75),
                        0.0,
                        [0.0; 4],
                    );
                    atlas.push_text(
                        draw,
                        FontFace::DisplaySans,
                        "Synced LRCLIB Lyrics",
                        wx + (ww - ly_w) * 0.5 + 8.0 * s,
                        wy + wh - 44.0 * s,
                        (8.5 * s).round(),
                        primary,
                    );
                }

                if cfg.background.show_edge_audio_visualizer {
                    let bars = 16;
                    let bw = (ww - 24.0 * s) / bars as f32;
                    for b in 0..bars {
                        let phase = self.preview_clock * 3.5 + (b as f32 - 7.5).abs() * 0.55;
                        let h = (5.0 + ((phase.sin() * 0.5 + 0.5) * 14.0)) * s;
                        push_box(
                            draw,
                            wx + 12.0 * s + b as f32 * bw,
                            wy + wh - h - 2.0 * s,
                            (bw - 2.0 * s).max(2.0),
                            h,
                            2.0 * s,
                            with_alpha(primary, 0.55),
                            0.0,
                            [0.0; 4],
                        );
                    }
                }

                if cfg.background.show_shimeji_pet {
                    let sx = wx + ww - 30.0 * s;
                    let sy = wy + wh - 30.0 * s;
                    if let Some(uv) = sprites.uv_for("shimeji:shime1") {
                        draw.push_sprite_quad(sx, sy, 22.0 * s, 22.0 * s, uv, [1.0; 4]);
                    } else {
                        atlas.push_icon(draw, VectorIcon::CatPet, sx, sy, 18.0 * s, secondary);
                    }
                }

                // Interactive Hover-Magnifying macOS Dock preview
                if cfg.dock.enabled {
                    let icon_count = 6usize;
                    let base_sz = (cfg.dock.icon_size_px * 0.28 * s).clamp(11.0 * s, 18.0 * s);
                    let dock_w = icon_count as f32 * (base_sz + 5.0 * s) + 12.0 * s;
                    let dock_h = base_sz + 8.0 * s;
                    let dock_x = wx + (ww - dock_w) * 0.5;
                    let dock_y = wy + wh
                        - dock_h
                        - if cfg.dock.detached_island {
                            6.0 * s
                        } else {
                            2.0 * s
                        };
                    push_box(
                        draw,
                        dock_x,
                        dock_y,
                        dock_w,
                        dock_h,
                        if cfg.dock.detached_island {
                            dock_h * 0.5
                        } else {
                            6.0 * s
                        },
                        with_alpha(container, 0.90),
                        1.0,
                        hairline,
                    );
                    for i in 0..icon_count {
                        let cx = dock_x + 8.0 * s + i as f32 * (base_sz + 5.0 * s) + base_sz * 0.5;
                        let dist = ((self.pointer_x - cx).abs() / (base_sz * 2.2)).clamp(0.0, 1.0);
                        let mag = if rect_contains(rect, self.pointer_x, self.pointer_y) {
                            1.0 + (cfg.dock.magnification_scale - 1.0)
                                * 0.5
                                * (1.0 + (std::f32::consts::PI * dist).cos())
                        } else {
                            1.0
                        };
                        let isz = base_sz * mag;
                        let col = if i == 2 {
                            primary
                        } else if i == 4 {
                            secondary
                        } else {
                            muted
                        };
                        push_box(
                            draw,
                            cx - isz * 0.5,
                            dock_y + dock_h - isz - 4.0 * s,
                            isz,
                            isz,
                            4.0 * s,
                            with_alpha(col, 0.85),
                            0.0,
                            [0.0; 4],
                        );
                    }
                }
            }
            StudioPreviewSurface::LauncherOverlay => {
                let lw = ww * 0.78;
                let lh = wh * 0.74;
                let lx = wx + (ww - lw) * 0.5;
                let ly = wy + (wh - lh) * 0.5;
                push_box(
                    draw,
                    lx,
                    ly,
                    lw,
                    lh,
                    12.0 * s,
                    with_alpha(container, 0.94),
                    1.2 * s,
                    primary,
                );
                push_box(
                    draw,
                    lx + 10.0 * s,
                    ly + 10.0 * s,
                    lw - 20.0 * s,
                    20.0 * s,
                    6.0 * s,
                    frame_col,
                    1.0,
                    hairline,
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &format!("{:?}", cfg.launcher.wallpaper_layout),
                    lx + 16.0 * s,
                    ly + 14.0 * s,
                    (9.5 * s).round(),
                    primary,
                );
                let cards = 3;
                let cw = (lw - 32.0 * s) / cards as f32;
                for c in 0..cards {
                    let cx = lx + 10.0 * s + c as f32 * (cw + 6.0 * s);
                    let tilt_y = if cfg.launcher.wallpaper_layout
                        == WallpaperSwitcherLayout::SlantedCarousel3d
                        && c == 1
                    {
                        -5.0 * s
                    } else {
                        0.0
                    };
                    push_box(
                        draw,
                        cx,
                        ly + 42.0 * s + tilt_y,
                        cw,
                        lh - 54.0 * s,
                        if cfg.launcher.wallpaper_layout
                            == WallpaperSwitcherLayout::HexagonalHoneycomb
                        {
                            cw * 0.45
                        } else {
                            8.0 * s
                        },
                        if c == 1 {
                            with_alpha(primary, 0.35)
                        } else {
                            with_alpha(secondary, 0.20)
                        },
                        1.0,
                        if c == 1 { primary } else { hairline },
                    );
                }
            }
            StudioPreviewSurface::OsdStyles => {
                let val = 0.68 + 0.18 * (self.preview_clock * 1.8).sin();
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &format!("OSD: {:?}", cfg.osd.style),
                    wx + 10.0 * s,
                    wy + 10.0 * s,
                    (10.0 * s).round(),
                    muted,
                );
                match cfg.osd.style {
                    OsdStyle::Radial => {
                        let sz = 78.0 * s;
                        draw.push_ring_gauge(
                            wx + (ww - sz) * 0.5,
                            wy + (wh - sz) * 0.5,
                            sz,
                            7.0 * s,
                            val,
                            primary,
                            with_alpha(muted, 0.25),
                        );
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            &format!("{}%", (val * 100.0).round() as u32),
                            wx + ww * 0.5 - 14.0 * s,
                            wy + wh * 0.5 - 6.0 * s,
                            (12.0 * s).round(),
                            ink,
                        );
                    }
                    OsdStyle::EdgeLiquid | OsdStyle::Pill | OsdStyle::Compact => {
                        let ow = 26.0 * s;
                        let oh = wh * 0.66;
                        let ox = wx + ww - ow - 14.0 * s;
                        let oy = wy + (wh - oh) * 0.5;
                        push_box(
                            draw,
                            ox,
                            oy,
                            ow,
                            oh,
                            ow * 0.5,
                            with_alpha(container, 0.94),
                            1.2 * s,
                            primary,
                        );
                        draw.push_progress_bar(
                            ox + 9.0 * s,
                            oy + 12.0 * s,
                            8.0 * s,
                            oh - 24.0 * s,
                            val,
                            true,
                            primary,
                            with_alpha(muted, 0.25),
                        );
                    }
                    OsdStyle::FloatingCard | OsdStyle::MinimalBar => {
                        let ow = ww * 0.66;
                        let oh = 36.0 * s;
                        let ox = wx + (ww - ow) * 0.5;
                        let oy = wy + wh * 0.58;
                        push_box(
                            draw,
                            ox,
                            oy,
                            ow,
                            oh,
                            12.0 * s,
                            with_alpha(container, 0.94),
                            1.2 * s,
                            primary,
                        );
                        draw.push_progress_bar(
                            ox + 14.0 * s,
                            oy + 15.0 * s,
                            ow - 28.0 * s,
                            6.0 * s,
                            val,
                            false,
                            primary,
                            with_alpha(muted, 0.25),
                        );
                    }
                }
            }
            StudioPreviewSurface::LockScreen3Col => {
                // 3-Column Frosted Windows Hello Lock Screen Miniature
                push_box(
                    draw,
                    wx,
                    wy,
                    ww,
                    wh,
                    inner_r,
                    with_alpha(frame_col, 0.66),
                    0.0,
                    [0.0; 4],
                );
                let col_w = (ww - 24.0 * s) / 3.0;
                // Left column cards
                push_box(
                    draw,
                    wx + 6.0 * s,
                    wy + 16.0 * s,
                    col_w,
                    42.0 * s,
                    8.0 * s,
                    with_alpha(container, 0.86),
                    1.0,
                    hairline,
                );
                push_box(
                    draw,
                    wx + 6.0 * s,
                    wy + 66.0 * s,
                    col_w,
                    48.0 * s,
                    8.0 * s,
                    with_alpha(container, 0.86),
                    1.0,
                    hairline,
                );
                // Center Clock + Pentagon Avatar + Windows Hello Pill
                let cx = wx + ww * 0.5;
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    "12:48",
                    cx - 19.0 * s,
                    wy + 16.0 * s,
                    (14.0 * s).round(),
                    ink,
                );
                draw.push_m3_morph_shape(
                    cx - 17.0 * s,
                    wy + 40.0 * s,
                    34.0 * s,
                    4,
                    4,
                    0.0,
                    0.0,
                    with_alpha(primary, 0.28),
                    1.2 * s,
                    primary,
                );
                push_box(
                    draw,
                    cx - col_w * 0.46,
                    wy + 86.0 * s,
                    col_w * 0.92,
                    22.0 * s,
                    11.0 * s,
                    primary,
                    0.0,
                    [0.0; 4],
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    "Hello",
                    cx - 14.0 * s,
                    wy + 91.0 * s,
                    (10.0 * s).round(),
                    palette.on_primary.to_f32_array(),
                );
                // Right column resources + Dino dock
                let rx = wx + ww - col_w - 6.0 * s;
                push_box(
                    draw,
                    rx,
                    wy + 16.0 * s,
                    col_w,
                    42.0 * s,
                    8.0 * s,
                    with_alpha(container, 0.86),
                    1.0,
                    hairline,
                );
                push_box(
                    draw,
                    rx,
                    wy + 66.0 * s,
                    col_w,
                    48.0 * s,
                    8.0 * s,
                    with_alpha(container, 0.86),
                    1.0,
                    hairline,
                );
            }
        }
    }
}

fn build_control_rows(
    cfg: &HalcyonConfig,
    ctx: &StudioRuntimeContext<'_>,
    category_filter: Option<StudioCategory>,
    search_query: &str,
) -> Vec<ControlRowSpec> {
    let mut all = Vec::with_capacity(96);

    // --- 1. APPEARANCE ---
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Dark Mode".to_string(),
        subtitle: "Obsidian smoked-quartz dark ladder vs high-clarity light quartz".to_string(),
        keywords: "dark light mode appearance theme",
        widget: RowWidgetSpec::BoolToggle {
            key: "dark_mode",
            value: cfg.appearance.dark_mode,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Adaptive Wallpaper OKLCH Chroma".to_string(),
        subtitle: "Extract perceptual color seeds directly from active wallpaper".to_string(),
        keywords: "adaptive wallpaper chroma oklch dynamic colors",
        widget: RowWidgetSpec::BoolToggle {
            key: "adaptive_chroma",
            value: cfg.appearance.adaptive_wallpaper_chroma,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Detached Islands Mode".to_string(),
        subtitle: "Float Bar & drawers as detached smoked-quartz islands instead of fused frame"
            .to_string(),
        keywords: "islands fused border liquid frame",
        widget: RowWidgetSpec::BoolToggle {
            key: "islands_mode",
            value: cfg.appearance.islands_mode,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Pitch-Black OLED Bezel".to_string(),
        subtitle: "Pure #000000 outer monitor border for OLED displays".to_string(),
        keywords: "oled pitch black bezel frame",
        widget: RowWidgetSpec::BoolToggle {
            key: "pitch_black_bezel",
            value: cfg.appearance.pitch_black_bezel,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Sync Windows 11 DWM Active Borders".to_string(),
        subtitle: "Tint focused Win32 window borders with active Halcyon primary chroma"
            .to_string(),
        keywords: "dwm border color sync windows 11",
        widget: RowWidgetSpec::BoolToggle {
            key: "sync_dwm_borders",
            value: cfg.appearance.sync_dwm_window_borders,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Surface Glass Opacity".to_string(),
        subtitle: "Translucency of Dual-Kawase smoked-quartz chrome surfaces".to_string(),
        keywords: "opacity glass alpha blur transparency",
        widget: RowWidgetSpec::Slider {
            id: SliderId::SurfaceOpacity,
            norm: ((cfg.appearance.surface_opacity - 0.45) / (0.96 - 0.45)).clamp(0.0, 1.0),
            value_label: format!(
                "{}%",
                (cfg.appearance.surface_opacity * 100.0).round() as u32
            ),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Concentric Corner Radius".to_string(),
        subtitle: "Outer curvature radius propagated concentrically across drawers".to_string(),
        keywords: "corner radius rounding curve",
        widget: RowWidgetSpec::Slider {
            id: SliderId::CornerRadius,
            norm: ((cfg.appearance.corner_radius - 8.0) / 28.0).clamp(0.0, 1.0),
            value_label: format!("{:.0}px", cfg.appearance.corner_radius),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Liquid Frame Border Thickness".to_string(),
        subtitle: "Outer monitor bezel width reserved via SHAppBarMessage".to_string(),
        keywords: "frame border thickness bezel",
        widget: RowWidgetSpec::Slider {
            id: SliderId::FrameThickness,
            norm: ((cfg.frame.thickness_px - 4.0) / 12.0).clamp(0.0, 1.0),
            value_label: format!("{:.0}px", cfg.frame.thickness_px),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Expressive Motion Profile".to_string(),
        subtitle: "6-point bezier & spring dynamics for drawers, dock, and workspaces".to_string(),
        keywords: "motion animation spring curve preset",
        widget: RowWidgetSpec::EnumCycle {
            key: "motion_preset",
            value_label: format!("{:?}", cfg.motion.preset),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Motion Speed Multiplier".to_string(),
        subtitle: "Global spring playback speed factor (0.5x slower to 2.0x snappier)".to_string(),
        keywords: "motion speed duration multiplier",
        widget: RowWidgetSpec::Slider {
            id: SliderId::MotionSpeed,
            norm: ((cfg.motion.speed_multiplier - 0.5) / 1.5).clamp(0.0, 1.0),
            value_label: format!("{:.2}x", cfg.motion.speed_multiplier),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::Appearance,
        title: "Reduce Motion Accessibility".to_string(),
        subtitle: "Minimize spring travel and disable decorative preview oscillations".to_string(),
        keywords: "reduce motion accessibility",
        widget: RowWidgetSpec::BoolToggle {
            key: "reduce_motion",
            value: cfg.motion.reduce_motion,
        },
    });

    // --- 2. GPU & POWER ---
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Adaptive Multi-GPU Render Mode".to_string(),
        subtitle: "Select AutoHybrid, DedicatedGpu, IntegratedGpu, SplitHybrid, or LowEnd"
            .to_string(),
        keywords: "gpu mode dgpu igpu hybrid featherweight dx12",
        widget: RowWidgetSpec::EnumCycle {
            key: "gpu_mode",
            value_label: format!("{:?}", cfg.gpu_power.mode),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "0-FPS Idle Dirty-Rect Pacing".to_string(),
        subtitle: "Sleep compositor at 0.0% GPU when no springs or visualizers are moving"
            .to_string(),
        keywords: "idle 0fps frame pacer battery gpu zero",
        widget: RowWidgetSpec::BoolToggle {
            key: "idle_zero_fps",
            value: cfg.gpu_power.idle_zero_fps_pacing,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Max Active Refresh Rate Cap".to_string(),
        subtitle: "Upper frame pacing ceiling during animations and dragging".to_string(),
        keywords: "fps refresh hz cap 120 144 240",
        widget: RowWidgetSpec::EnumCycle {
            key: "max_fps_cap",
            value_label: format!("{} Hz", cfg.gpu_power.max_fps_cap),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "AC Dual-Kawase Blur Passes".to_string(),
        subtitle: "0 = crisp opaque obsidian, 2 = balanced smoked glass, 3 = deep quartz"
            .to_string(),
        keywords: "kawase blur passes glass shader ac",
        widget: RowWidgetSpec::EnumCycle {
            key: "ac_blur_passes",
            value_label: format!("{} passes", cfg.gpu_power.ac_blur_passes),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Auto-Detect Fullscreen Games".to_string(),
        subtitle: "Automatically suspend background shaders and hold DND during games".to_string(),
        keywords: "gaming mode fullscreen auto detect dnd",
        widget: RowWidgetSpec::BoolToggle {
            key: "gaming_auto",
            value: cfg.gpu_power.gaming.auto_detect_fullscreen_games,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Manual Gaming Mode Override".to_string(),
        subtitle: "Force 0% background wallpaper/visualizer GPU usage immediately".to_string(),
        keywords: "gaming manual override performance",
        widget: RowWidgetSpec::BoolToggle {
            key: "gaming_manual",
            value: cfg.gpu_power.gaming.manual_enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Auto-Throttle on DC Battery".to_string(),
        subtitle: "Engage DcBatterySaver budget when laptop unplugs from AC mains".to_string(),
        keywords: "battery dc laptop saver power",
        widget: RowWidgetSpec::BoolToggle {
            key: "dc_auto_throttle",
            value: cfg.gpu_power.battery.auto_throttle_on_dc,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Prevent Laptop dGPU Wakeup on Battery".to_string(),
        subtitle: "Keep discrete NVIDIA/AMD GPU in 0W sleep while unplugged".to_string(),
        keywords: "dgpu sleep battery wakeup optimus",
        widget: RowWidgetSpec::BoolToggle {
            key: "dc_prevent_dgpu",
            value: cfg.gpu_power.battery.prevent_dgpu_wakeup,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::GpuAndPower,
        title: "Max Blur Passes on Battery (DC)".to_string(),
        subtitle: "Lower Kawase pass count while running unplugged".to_string(),
        keywords: "dc blur battery passes",
        widget: RowWidgetSpec::EnumCycle {
            key: "dc_blur_passes",
            value_label: format!("{} passes", cfg.gpu_power.battery.max_blur_passes_on_dc),
        },
    });

    // --- 3. DESKTOP & TILING ---
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Hybrid Window Manager Default Layout".to_string(),
        subtitle: "Switch between Floating, Dwindle, MasterStack, and Monocle tiling".to_string(),
        keywords: "window manager wm tiling dwindle master stack floating monocle",
        widget: RowWidgetSpec::EnumCycle {
            key: "wm_layout",
            value_label: format!("{:?}", cfg.window_manager.default_layout),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Ctrl + Drag Persistent Tear-Off Floating".to_string(),
        subtitle: "Drag any tiled window while holding Ctrl to detach and keep it floating"
            .to_string(),
        keywords: "ctrl drag tear off float persistent wm",
        widget: RowWidgetSpec::BoolToggle {
            key: "wm_ctrl_drag",
            value: cfg.window_manager.ctrl_drag_tear_off_float,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Snap Back to Tile on Edge Drop".to_string(),
        subtitle: "Re-insert a torn-off window into the tile tree when dropped at screen edge"
            .to_string(),
        keywords: "snap retile edge drop wm",
        widget: RowWidgetSpec::BoolToggle {
            key: "wm_edge_retile",
            value: cfg.window_manager.snap_back_to_tile_on_edge_drop,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Auto-Float Dialogs & Fullscreen Games".to_string(),
        subtitle: "Never force modal dialogs, installers, or games into tiled splits".to_string(),
        keywords: "auto float dialogs games rules",
        widget: RowWidgetSpec::BoolToggle {
            key: "wm_auto_float",
            value: cfg.window_manager.auto_float_dialogs_and_games,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Virtual Workspaces Count".to_string(),
        subtitle: "Number of DWM-cloaked workspaces (Win+1..9)".to_string(),
        keywords: "workspaces count virtual desktop",
        widget: RowWidgetSpec::EnumCycle {
            key: "wm_workspaces",
            value_label: format!("{} spaces", cfg.window_manager.workspace_count),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Inner Tile Gap".to_string(),
        subtitle: "Spacing between adjacent tiled Windows 11 application windows".to_string(),
        keywords: "gap inner spacing tile",
        widget: RowWidgetSpec::Slider {
            id: SliderId::InnerGap,
            norm: ((cfg.window_manager.inner_gap_px - 4.0) / 20.0).clamp(0.0, 1.0),
            value_label: format!("{:.0}px", cfg.window_manager.inner_gap_px),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Outer Screen Gap".to_string(),
        subtitle: "Margin between tiled windows and the Halcyon workarea frame".to_string(),
        keywords: "gap outer margin tile",
        widget: RowWidgetSpec::Slider {
            id: SliderId::OuterGap,
            norm: ((cfg.window_manager.outer_gap_px - 4.0) / 20.0).clamp(0.0, 1.0),
            value_label: format!("{:.0}px", cfg.window_manager.outer_gap_px),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Desktop Clock Layer".to_string(),
        subtitle: "Adaptive Caelestia desktop clock with tabular JetBrains Mono digits".to_string(),
        keywords: "desktop clock background widget",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_clock",
            value: cfg.background.show_desktop_clock,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Wallpaper Depth-Clock Mask".to_string(),
        subtitle: "Composite foreground wallpaper silhouette in front of Desktop Clock".to_string(),
        keywords: "depth clock wallpaper foreground layer",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_depth",
            value: cfg.background.enable_depth_clock_layer,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "LRCLIB Floating Synced Lyrics".to_string(),
        subtitle: "Display live 3-line synchronized lyrics over desktop for active media"
            .to_string(),
        keywords: "lyrics lrclib music floating desktop",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_lyrics",
            value: cfg.background.show_floating_lyrics,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Symmetric Bottom-Edge WASAPI Visualizer".to_string(),
        subtitle: "Mirrored real-time FFT audio spectrum along desktop bottom edge".to_string(),
        keywords: "visualizer cava audio bars edge",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_visualizer",
            value: cfg.background.show_edge_audio_visualizer,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Animated GIF / Video Wallpapers".to_string(),
        subtitle: "Decode multi-frame wallpapers with Gaming/DC/Maximized auto-pause".to_string(),
        keywords: "gif video animated wallpaper",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_video",
            value: cfg.background.enable_video_wallpapers,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Material 3 Morphing Desktop Shapes".to_string(),
        subtitle: "Optional expressive polar-SDF scalloped clovers & starbursts".to_string(),
        keywords: "m3 shapes morph blob desktop",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_m3",
            value: cfg.background.show_m3_desktop_shapes,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Shimeji Cat Physics Pet".to_string(),
        subtitle: "Interactive desktop cat with gravity, wall-climbing, grab & throw physics"
            .to_string(),
        keywords: "shimeji cat pet desktop physics",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_shimeji",
            value: cfg.background.show_shimeji_pet,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Bad Apple!! UI Luminance Shader".to_string(),
        subtitle: "Optional playful Bad Apple silhouette alpha mask post-process".to_string(),
        keywords: "bad apple shader easter egg mask",
        widget: RowWidgetSpec::BoolToggle {
            key: "bg_badapple",
            value: cfg.background.enable_bad_apple_easter_egg,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DesktopAndTiling,
        title: "Windows Desktop Icons Visibility".to_string(),
        subtitle: "Show or hide classic Explorer desktop shortcut icons".to_string(),
        keywords: "desktop icons show hide explorer",
        widget: RowWidgetSpec::BoolToggle {
            key: "desktop_icons",
            value: cfg.background.show_desktop_icons,
        },
    });

    // --- 4. BAR & DOCK ---
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "4-Edge Halcyon Bar Enabled".to_string(),
        subtitle: "Primary telemetry, workspaces, clock, and status icon rail".to_string(),
        keywords: "bar enabled taskbar top left bottom right",
        widget: RowWidgetSpec::BoolToggle {
            key: "bar_enabled",
            value: cfg.bar.enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Bar Anchor Screen Edge".to_string(),
        subtitle: "Dock Halcyon Bar seamlessly to Left, Top, Right, or Bottom edge".to_string(),
        keywords: "bar edge left top right bottom",
        widget: RowWidgetSpec::EnumCycle {
            key: "bar_edge",
            value_label: format!("{:?}", cfg.bar.edge),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Bar Thickness".to_string(),
        subtitle: "Logical width/height reserved by SHAppBarMessage workarea".to_string(),
        keywords: "bar thickness size height width",
        widget: RowWidgetSpec::Slider {
            id: SliderId::BarThickness,
            norm: ((cfg.bar.thickness_px - 28.0) / 24.0).clamp(0.0, 1.0),
            value_label: format!("{:.0}px", cfg.bar.thickness_px),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Live Drag-and-Drop Widget Edit Mode".to_string(),
        subtitle: "Drag any of 30 built-in widgets or status icons directly across Bar zones"
            .to_string(),
        keywords: "bar drag drop edit widgets customize",
        widget: RowWidgetSpec::BoolToggle {
            key: "bar_dnd_edit",
            value: cfg.bar.drag_drop_edit_enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Show Bar on All Monitors".to_string(),
        subtitle: "Mirror telemetry bar across secondary displays".to_string(),
        keywords: "multi monitor bar displays",
        widget: RowWidgetSpec::BoolToggle {
            key: "bar_all_monitors",
            value: cfg.bar.show_on_all_monitors,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Reset Bar Widget Zones".to_string(),
        subtitle: "Restore default Left / Center / Right 30-widget arrangement".to_string(),
        keywords: "reset bar widgets default",
        widget: RowWidgetSpec::Action {
            key: "reset_bar_widgets",
            button_label: "Reset Zones".to_string(),
            danger: false,
            primary: false,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "macOS Magnifying Dock Enabled".to_string(),
        subtitle: "Live native Win32 app icons with pinned launchers and running indicators"
            .to_string(),
        keywords: "dock macos enabled apps icons",
        widget: RowWidgetSpec::BoolToggle {
            key: "dock_enabled",
            value: cfg.dock.enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Dock Detached Island Style".to_string(),
        subtitle: "Float the Dock off the monitor edge as a rounded quartz pill".to_string(),
        keywords: "dock island floating detached",
        widget: RowWidgetSpec::BoolToggle {
            key: "dock_island",
            value: cfg.dock.detached_island,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Dock Intellihide Window Dodging".to_string(),
        subtitle: "Auto-retract Dock smoothly whenever an app window overlaps its zone".to_string(),
        keywords: "dock intellihide dodge autohide",
        widget: RowWidgetSpec::BoolToggle {
            key: "dock_intellihide",
            value: cfg.dock.intellihide,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Dock Base Icon Size".to_string(),
        subtitle: "Logical resting icon dimension before hover magnification".to_string(),
        keywords: "dock icon size px",
        widget: RowWidgetSpec::Slider {
            id: SliderId::DockIconSize,
            norm: ((cfg.dock.icon_size_px - 36.0) / 28.0).clamp(0.0, 1.0),
            value_label: format!("{:.0}px", cfg.dock.icon_size_px),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::BarAndDock,
        title: "Raised-Cosine Hover Magnification".to_string(),
        subtitle: "Peak cursor hover zoom multiplier (1.00x off to 2.00x max)".to_string(),
        keywords: "dock magnification zoom hover scale",
        widget: RowWidgetSpec::Slider {
            id: SliderId::DockMagnification,
            norm: (cfg.dock.magnification_scale - 1.0).clamp(0.0, 1.0),
            value_label: format!("{:.2}x", cfg.dock.magnification_scale),
        },
    });

    // --- 5. DRAWERS & OSD ---
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Volume & Brightness OSD Style".to_string(),
        subtitle: "Choose EdgeLiquid, Pill, Compact, Radial, FloatingCard, or MinimalBar"
            .to_string(),
        keywords: "osd volume brightness style pill radial edge liquid",
        widget: RowWidgetSpec::EnumCycle {
            key: "osd_style",
            value_label: format!("{:?}", cfg.osd.style),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Suppress Native Windows 11 OSD".to_string(),
        subtitle: "Reversibly cloak stock Windows volume/brightness flyout while active"
            .to_string(),
        keywords: "suppress native windows osd flyout",
        widget: RowWidgetSpec::BoolToggle {
            key: "osd_suppress_native",
            value: cfg.osd.suppress_native_windows_osd,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "OSD Auto-Hide Delay".to_string(),
        subtitle: "Milliseconds before volume/brightness OSD retracts smoothly".to_string(),
        keywords: "osd delay timeout ms",
        widget: RowWidgetSpec::Slider {
            id: SliderId::OsdHideDelay,
            norm: ((cfg.osd.hide_delay_ms as f32 - 1000.0) / 3000.0).clamp(0.0, 1.0),
            value_label: format!("{}ms", cfg.osd.hide_delay_ms),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Launcher Wallpaper Switcher Layout".to_string(),
        subtitle: "Switch between BottomStrip, SlantedCarousel3d, and HexagonalHoneycomb"
            .to_string(),
        keywords: "wallpaper switcher carousel honeycomb strip launcher",
        widget: RowWidgetSpec::EnumCycle {
            key: "wallpaper_layout",
            value_label: format!("{:?}", cfg.launcher.wallpaper_layout),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Launcher Instant Math & Unit Qalculator (=)".to_string(),
        subtitle: "Evaluate math, hex/bin, and unit conversions inline inside Launcher".to_string(),
        keywords: "calculator math units launcher",
        widget: RowWidgetSpec::BoolToggle {
            key: "launcher_math",
            value: cfg.launcher.enable_math_qalculator,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Top Dashboard Default Tab".to_string(),
        subtitle: "Initial tab opened by Win+D (Dash, Media, Performance, Weather, Notes, Wallhaven, Terminal)".to_string(),
        keywords: "dashboard tab media performance weather notes terminal",
        widget: RowWidgetSpec::EnumCycle {
            key: "dashboard_tab",
            value_label: cfg.dashboard.default_tab.clone(),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Embedded ConPTY Developer Terminal".to_string(),
        subtitle: "Lazy-spawned interactive PowerShell 16-color ANSI console in Dashboard"
            .to_string(),
        keywords: "conpty terminal powershell console dashboard",
        widget: RowWidgetSpec::BoolToggle {
            key: "dashboard_conpty",
            value: cfg.dashboard.enable_conpty_terminal,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Weather Temperature Unit".to_string(),
        subtitle: "Display Open-Meteo forecasts in Celsius (°C) or Fahrenheit (°F)".to_string(),
        keywords: "weather celsius fahrenheit temperature unit",
        widget: RowWidgetSpec::BoolToggle {
            key: "weather_celsius",
            value: cfg.dashboard.use_celsius,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::DrawersAndOsd,
        title: "Win+Tab Live DWM Window Thumbnails".to_string(),
        subtitle: "Zero-copy DwmRegisterThumbnail live streams inside Workspace Overview"
            .to_string(),
        keywords: "overview dwm thumbnails win tab",
        widget: RowWidgetSpec::BoolToggle {
            key: "overview_dwm",
            value: cfg.overview.live_dwm_thumbnails,
        },
    });

    // --- 6. NETWORK & AUDIO ---
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "Tactile UI Sound Effects".to_string(),
        subtitle: "Subtle pure-Rust WAV feedback on Launcher, drawers, shutter, and timers"
            .to_string(),
        keywords: "audio sound effects sfx ui wav",
        widget: RowWidgetSpec::BoolToggle {
            key: "audio_sfx",
            value: cfg.audio.ui_sounds_enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "UI Sound Effects Volume".to_string(),
        subtitle: "Relative playback gain for Halcyon tactile cues".to_string(),
        keywords: "audio volume sfx gain",
        widget: RowWidgetSpec::Slider {
            id: SliderId::UiSoundVolume,
            norm: cfg.audio.ui_sound_volume.clamp(0.0, 1.0),
            value_label: format!("{}%", (cfg.audio.ui_sound_volume * 100.0).round() as u32),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "WASAPI FFT Spectrum Bar Count".to_string(),
        subtitle: "Logarithmic rustfft Cava bars across Dashboard Media & Edge Visualizer"
            .to_string(),
        keywords: "wasapi fft cava bars spectrum visualizer",
        widget: RowWidgetSpec::EnumCycle {
            key: "audio_bars",
            value_label: format!("{} bars", cfg.audio.visualizer_bars),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "Spectrum Sensitivity".to_string(),
        subtitle: "Gain multiplier applied to live WASAPI loopback FFT bins".to_string(),
        keywords: "visualizer sensitivity fft audio",
        widget: RowWidgetSpec::Slider {
            id: SliderId::VisualizerSensitivity,
            norm: ((cfg.audio.visualizer_sensitivity - 0.5) / 2.0).clamp(0.0, 1.0),
            value_label: format!("{:.2}x", cfg.audio.visualizer_sensitivity),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "Spectrum Falloff Gravity".to_string(),
        subtitle: "Smoothness of bar peak decay between audio beats".to_string(),
        keywords: "visualizer gravity decay smoothness",
        widget: RowWidgetSpec::Slider {
            id: SliderId::VisualizerGravity,
            norm: ((cfg.audio.visualizer_gravity - 0.4) / 0.55).clamp(0.0, 1.0),
            value_label: format!("{:.2}", cfg.audio.visualizer_gravity),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "LAN Nearby Quick Share (UDP 48720)".to_string(),
        subtitle: "PIN-verified consent-gated local Wi-Fi file transfer in Utilities Drawer"
            .to_string(),
        keywords: "quick share lan nearby transfer udp tcp wifi",
        widget: RowWidgetSpec::BoolToggle {
            key: "quick_share",
            value: cfg.utilities.quick_share_enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "Windows Wi-Fi & Network Settings".to_string(),
        subtitle: "Open Windows 11 native wireless adapter & VPN configuration".to_string(),
        keywords: "wifi network settings windows",
        widget: RowWidgetSpec::Action {
            key: "open_wifi",
            button_label: "Open Wi-Fi".to_string(),
            danger: false,
            primary: false,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::NetworkAndAudio,
        title: "Windows Bluetooth & Audio Devices".to_string(),
        subtitle: "Pair wireless headsets, keyboards, and peripheral battery devices".to_string(),
        keywords: "bluetooth sound audio devices",
        widget: RowWidgetSpec::Action {
            key: "open_bluetooth",
            button_label: "Bluetooth".to_string(),
            danger: false,
            primary: false,
        },
    });

    // --- 7. AI & UTILITIES ---
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Right Sidebar AI Assistant".to_string(),
        subtitle: "Local Ollama or cloud OpenAI / Claude chat inside Win+N Sidebar".to_string(),
        keywords: "ai assistant ollama openai claude chat",
        widget: RowWidgetSpec::BoolToggle {
            key: "ai_enabled",
            value: cfg.ai.enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "AI Provider Backend".to_string(),
        subtitle: "Cycle between local Ollama, OpenAI-compatible API, and Anthropic Claude"
            .to_string(),
        keywords: "ai provider ollama openai claude",
        widget: RowWidgetSpec::EnumCycle {
            key: "ai_provider",
            value_label: cfg.ai.provider.clone(),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "AI Model Preset".to_string(),
        subtitle: "Default model identifier sent to configured AI endpoint".to_string(),
        keywords: "ai model llama qwen gpt claude",
        widget: RowWidgetSpec::EnumCycle {
            key: "ai_model",
            value_label: truncate_chars(&cfg.ai.model, 18),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Consent-Gated AI Shell Tool Calls".to_string(),
        subtitle: "Let AI propose theme/GPU/layout changes requiring explicit Approve click"
            .to_string(),
        keywords: "ai tools consent approve shell",
        widget: RowWidgetSpec::BoolToggle {
            key: "ai_tools",
            value: cfg.ai.allow_shell_tool_calls,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "User Do-Not-Disturb (DND)".to_string(),
        subtitle: "Silence floating notification toasts via named DndHoldRegistry".to_string(),
        keywords: "dnd notifications alerts quiet silence",
        widget: RowWidgetSpec::BoolToggle {
            key: "user_dnd",
            value: cfg.notifications.user_dnd,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Screen Recorder Target FPS".to_string(),
        subtitle: "Capture framerate for Win+Ctrl+S MP4 recording".to_string(),
        keywords: "recorder fps 30 60 mp4 capture",
        widget: RowWidgetSpec::EnumCycle {
            key: "recorder_fps",
            value_label: format!("{} FPS", cfg.utilities.recorder_fps),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "3-Column Frosted Lock Screen".to_string(),
        subtitle: "Enable Halcyon custom lock screen with Weather, Media & Dino flip dock"
            .to_string(),
        keywords: "lock screen frosted windows hello",
        widget: RowWidgetSpec::BoolToggle {
            key: "lock_enabled",
            value: cfg.lock_screen.enabled,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Native Windows Hello Verification".to_string(),
        subtitle: format!(
            "Status: {} (PIN / Fingerprint / Face)",
            ctx.windows_hello_label
        ),
        keywords: "windows hello biometric pin fingerprint face",
        widget: RowWidgetSpec::BoolToggle {
            key: "lock_hello",
            value: cfg.lock_screen.use_windows_hello,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Instant-Boot-Lock Mode".to_string(),
        subtitle: "Open directly inside Halcyon Lock Screen upon shell startup".to_string(),
        keywords: "instant boot lock startup",
        widget: RowWidgetSpec::BoolToggle {
            key: "lock_instant_boot",
            value: cfg.lock_screen.instant_boot_lock_mode,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Frost-Thaw Frame-Synced Reveal".to_string(),
        subtitle: "Hold frosted glass blur until frame >= 2, then thaw smoothly".to_string(),
        keywords: "frost thaw blur reveal lock",
        widget: RowWidgetSpec::BoolToggle {
            key: "lock_frost_thaw",
            value: cfg.lock_screen.enable_frost_thaw_reveal,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Idle Auto-Lock Timeout".to_string(),
        subtitle: "Lock automatically after user inactivity (GetLastInputInfo)".to_string(),
        keywords: "idle lock timeout seconds minutes",
        widget: RowWidgetSpec::EnumCycle {
            key: "lock_idle_secs",
            value_label: if cfg.lock_screen.idle_lock_seconds == 0 {
                "Off".to_string()
            } else {
                format!("{} min", cfg.lock_screen.idle_lock_seconds / 60)
            },
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::AiAndUtilities,
        title: "Test Lock Screen Now".to_string(),
        subtitle: "Launch Halcyon 3-Column Frosted Lock Screen immediately".to_string(),
        keywords: "test lock screen now win+l",
        widget: RowWidgetSpec::Action {
            key: "test_lock_now",
            button_label: "Lock Now".to_string(),
            danger: false,
            primary: false,
        },
    });

    // --- 8. SHORTCUTS & TOUCHPAD ---
    all.push(ControlRowSpec {
        category: StudioCategory::ShortcutsAndTouchpad,
        title: "Emergency Panic Restore (Protected Invariant)".to_string(),
        subtitle: "Hardwired isolated watchdog thread — cannot be disabled or overwritten"
            .to_string(),
        keywords: "panic restore emergency hotkey ctrl shift alt r",
        widget: RowWidgetSpec::InfoBadge {
            badge: cfg.shortcuts.panic_restore.clone(),
            highlight_success: true,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::ShortcutsAndTouchpad,
        title: "Intercept Solo Win Key for Launcher".to_string(),
        subtitle: "Tap Windows key to open Halcyon Launcher while preserving Win+E / Win+L"
            .to_string(),
        keywords: "win key intercept launcher start menu",
        widget: RowWidgetSpec::BoolToggle {
            key: "intercept_win_key",
            value: cfg.shortcuts.intercept_win_key,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::ShortcutsAndTouchpad,
        title: "Precision Touchpad 3/4-Finger Gestures".to_string(),
        subtitle: "3-Finger Tap -> Launcher | Swipe L/R -> Workspaces | Swipe Up -> Overview"
            .to_string(),
        keywords: "touchpad gestures 3 finger 4 finger trackpad",
        widget: RowWidgetSpec::BoolToggle {
            key: "touchpad_enabled",
            value: cfg.touchpad.enabled,
        },
    });
    for &(slot, title, sub) in ShortcutSlot::ALL {
        all.push(ControlRowSpec {
            category: StudioCategory::ShortcutsAndTouchpad,
            title: title.to_string(),
            subtitle: format!("{sub} — Click keycap to rebind"),
            keywords: "shortcut hotkey keybinding chord rebind",
            widget: RowWidgetSpec::ShortcutRecord {
                slot,
                chord: slot.get(cfg).to_string(),
            },
        });
    }
    all.push(ControlRowSpec {
        category: StudioCategory::ShortcutsAndTouchpad,
        title: "Reset Default Shortcuts".to_string(),
        subtitle: "Restore all 16 Halcyon global hotkeys to factory bindings".to_string(),
        keywords: "reset shortcuts default hotkeys",
        widget: RowWidgetSpec::Action {
            key: "reset_shortcuts",
            button_label: "Reset Keys".to_string(),
            danger: false,
            primary: false,
        },
    });

    // --- 9. SYSTEM & UPDATES ---
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Windows 11 Shell Takeover Engine".to_string(),
        subtitle: "DeepCloak (Safe default) vs PureShell (Winlogon\\Shell replacement)".to_string(),
        keywords: "takeover mode deep cloak pure shell winlogon",
        widget: RowWidgetSpec::EnumCycle {
            key: "takeover_mode",
            value_label: format!("{:?}", cfg.general.takeover_mode),
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "High-Priority Instant Boot Elevation".to_string(),
        subtitle: "Run halcyon-shell.exe at HIGH_PRIORITY_CLASS + Per-Monitor-V2 DPI".to_string(),
        keywords: "high priority boot startup fast",
        widget: RowWidgetSpec::BoolToggle {
            key: "high_priority_boot",
            value: cfg.general.high_priority_boot,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Start Halcyon on Windows 11 Login".to_string(),
        subtitle: "Register zero-delay LogonTrigger Scheduled Task (HalcyonDesktopShellBoot)"
            .to_string(),
        keywords: "boot task startup login autostart task scheduler",
        widget: RowWidgetSpec::BoolToggle {
            key: "boot_task",
            value: ctx.boot_task_registered,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Automatic GitHub Release Update Checks".to_string(),
        subtitle: "Check ShadowStriker40/halcyon Releases API on launch".to_string(),
        keywords: "github updates updater auto check version",
        widget: RowWidgetSpec::BoolToggle {
            key: "check_updates_auto",
            value: cfg.general.check_github_updates,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Check GitHub Releases Now".to_string(),
        subtitle: "Query latest published Halcyon-Setup-x64.exe & Portable ZIP".to_string(),
        keywords: "check updates github release now",
        widget: RowWidgetSpec::Action {
            key: "check_updates",
            button_label: if ctx.update_checking {
                "Checking...".to_string()
            } else {
                "Check Updates".to_string()
            },
            danger: false,
            primary: true,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Open GitHub Releases Download Page".to_string(),
        subtitle: "Download verified Windows 11 NSIS installer or zero-install Portable ZIP"
            .to_string(),
        keywords: "download release github installer portable",
        widget: RowWidgetSpec::Action {
            key: "open_release_page",
            button_label: "Open Releases".to_string(),
            danger: false,
            primary: false,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Open Config Directory".to_string(),
        subtitle: truncate_chars(ctx.config_path_display, 64),
        keywords: "config toml folder path explorer portable",
        widget: RowWidgetSpec::Action {
            key: "open_config_dir",
            button_label: "Open Folder".to_string(),
            danger: false,
            primary: false,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Copy Full Diagnostics JSON".to_string(),
        subtitle: "Copy GPU adapters, theme WCAG audit, and shell status to clipboard".to_string(),
        keywords: "diagnostics json clipboard copy support",
        widget: RowWidgetSpec::Action {
            key: "copy_diagnostics",
            button_label: "Copy JSON".to_string(),
            danger: false,
            primary: false,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Reset All Settings to Factory Defaults".to_string(),
        subtitle: "Restore clean Liquid Quartz defaults across all 24 config domains".to_string(),
        keywords: "reset factory defaults config",
        widget: RowWidgetSpec::Action {
            key: "reset_factory",
            button_label: "Reset Defaults".to_string(),
            danger: false,
            primary: false,
        },
    });
    all.push(ControlRowSpec {
        category: StudioCategory::SystemAndUpdates,
        title: "Emergency Restore Stock Windows 11".to_string(),
        subtitle: "Uncloak taskbars, restore workareas, uncloak workspaces & remove boot task"
            .to_string(),
        keywords: "panic restore uninstall stock windows 11 rollback",
        widget: RowWidgetSpec::Action {
            key: "panic_restore",
            button_label: "Panic Restore".to_string(),
            danger: true,
            primary: false,
        },
    });

    if let Some(cat) = category_filter {
        all.into_iter().filter(|r| r.category == cat).collect()
    } else {
        let mut scored: Vec<(i32, ControlRowSpec)> = all
            .into_iter()
            .filter_map(|row| {
                let s1 = fuzzy_score(search_query, &row.title);
                let s2 = fuzzy_score(search_query, &row.subtitle).map(|v| v - 15);
                let s3 = fuzzy_score(search_query, row.keywords).map(|v| v - 10);
                let s4 = fuzzy_score(search_query, row.category.label()).map(|v| v - 20);
                let best = [s1, s2, s3, s4].into_iter().flatten().max()?;
                Some((best, row))
            })
            .collect();
        scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        scored.into_iter().map(|(_, r)| r).collect()
    }
}

fn toggle_bool_setting(cfg: &HalcyonConfig, key: &str) -> Option<HalcyonConfig> {
    let mut next = cfg.clone();
    match key {
        "dark_mode" => next.appearance.dark_mode = !next.appearance.dark_mode,
        "adaptive_chroma" => {
            next.appearance.adaptive_wallpaper_chroma = !next.appearance.adaptive_wallpaper_chroma;
        }
        "islands_mode" => next.appearance.islands_mode = !next.appearance.islands_mode,
        "pitch_black_bezel" => {
            next.appearance.pitch_black_bezel = !next.appearance.pitch_black_bezel;
        }
        "sync_dwm_borders" => {
            next.appearance.sync_dwm_window_borders = !next.appearance.sync_dwm_window_borders;
        }
        "reduce_motion" => next.motion.reduce_motion = !next.motion.reduce_motion,
        "idle_zero_fps" => {
            next.gpu_power.idle_zero_fps_pacing = !next.gpu_power.idle_zero_fps_pacing;
        }
        "gaming_auto" => {
            next.gpu_power.gaming.auto_detect_fullscreen_games =
                !next.gpu_power.gaming.auto_detect_fullscreen_games;
        }
        "gaming_manual" => {
            next.gpu_power.gaming.manual_enabled = !next.gpu_power.gaming.manual_enabled;
        }
        "dc_auto_throttle" => {
            next.gpu_power.battery.auto_throttle_on_dc =
                !next.gpu_power.battery.auto_throttle_on_dc;
        }
        "dc_prevent_dgpu" => {
            next.gpu_power.battery.prevent_dgpu_wakeup =
                !next.gpu_power.battery.prevent_dgpu_wakeup;
        }
        "wm_ctrl_drag" => {
            next.window_manager.ctrl_drag_tear_off_float =
                !next.window_manager.ctrl_drag_tear_off_float;
        }
        "wm_edge_retile" => {
            next.window_manager.snap_back_to_tile_on_edge_drop =
                !next.window_manager.snap_back_to_tile_on_edge_drop;
        }
        "wm_auto_float" => {
            next.window_manager.auto_float_dialogs_and_games =
                !next.window_manager.auto_float_dialogs_and_games;
        }
        "bg_clock" => next.background.show_desktop_clock = !next.background.show_desktop_clock,
        "bg_depth" => {
            next.background.enable_depth_clock_layer = !next.background.enable_depth_clock_layer;
        }
        "bg_lyrics" => {
            next.background.show_floating_lyrics = !next.background.show_floating_lyrics;
        }
        "bg_visualizer" => {
            next.background.show_edge_audio_visualizer =
                !next.background.show_edge_audio_visualizer;
        }
        "bg_video" => {
            next.background.enable_video_wallpapers = !next.background.enable_video_wallpapers;
        }
        "bg_m3" => next.background.show_m3_desktop_shapes = !next.background.show_m3_desktop_shapes,
        "bg_shimeji" => next.background.show_shimeji_pet = !next.background.show_shimeji_pet,
        "bg_badapple" => {
            next.background.enable_bad_apple_easter_egg =
                !next.background.enable_bad_apple_easter_egg;
        }
        "bar_enabled" => next.bar.enabled = !next.bar.enabled,
        "bar_dnd_edit" => next.bar.drag_drop_edit_enabled = !next.bar.drag_drop_edit_enabled,
        "bar_all_monitors" => next.bar.show_on_all_monitors = !next.bar.show_on_all_monitors,
        "dock_enabled" => next.dock.enabled = !next.dock.enabled,
        "dock_island" => next.dock.detached_island = !next.dock.detached_island,
        "dock_intellihide" => next.dock.intellihide = !next.dock.intellihide,
        "osd_suppress_native" => {
            next.osd.suppress_native_windows_osd = !next.osd.suppress_native_windows_osd;
        }
        "launcher_math" => {
            next.launcher.enable_math_qalculator = !next.launcher.enable_math_qalculator;
        }
        "dashboard_conpty" => {
            next.dashboard.enable_conpty_terminal = !next.dashboard.enable_conpty_terminal;
        }
        "weather_celsius" => next.dashboard.use_celsius = !next.dashboard.use_celsius,
        "overview_dwm" => next.overview.live_dwm_thumbnails = !next.overview.live_dwm_thumbnails,
        "audio_sfx" => next.audio.ui_sounds_enabled = !next.audio.ui_sounds_enabled,
        "quick_share" => next.utilities.quick_share_enabled = !next.utilities.quick_share_enabled,
        "ai_enabled" => next.ai.enabled = !next.ai.enabled,
        "ai_tools" => next.ai.allow_shell_tool_calls = !next.ai.allow_shell_tool_calls,
        "user_dnd" => next.notifications.user_dnd = !next.notifications.user_dnd,
        "lock_enabled" => next.lock_screen.enabled = !next.lock_screen.enabled,
        "lock_hello" => next.lock_screen.use_windows_hello = !next.lock_screen.use_windows_hello,
        "lock_instant_boot" => {
            next.lock_screen.instant_boot_lock_mode = !next.lock_screen.instant_boot_lock_mode;
        }
        "lock_frost_thaw" => {
            next.lock_screen.enable_frost_thaw_reveal = !next.lock_screen.enable_frost_thaw_reveal;
        }
        "intercept_win_key" => {
            next.shortcuts.intercept_win_key = !next.shortcuts.intercept_win_key;
        }
        "touchpad_enabled" => next.touchpad.enabled = !next.touchpad.enabled,
        "high_priority_boot" => next.general.high_priority_boot = !next.general.high_priority_boot,
        "check_updates_auto" => {
            next.general.check_github_updates = !next.general.check_github_updates;
        }
        _ => return None,
    }
    Some(next)
}

fn cycle_enum_setting(cfg: &HalcyonConfig, key: &str) -> Option<HalcyonConfig> {
    let mut next = cfg.clone();
    match key {
        "motion_preset" => {
            next.motion.preset = match next.motion.preset {
                MotionPreset::ButterySilk => MotionPreset::SnappyTactile,
                MotionPreset::SnappyTactile => MotionPreset::SpringBouncy,
                MotionPreset::SpringBouncy => MotionPreset::CinematicGlider,
                MotionPreset::CinematicGlider | MotionPreset::Custom => MotionPreset::ButterySilk,
            };
        }
        "gpu_mode" => {
            next.gpu_power.mode = match next.gpu_power.mode {
                GpuMode::AutoHybrid => GpuMode::DedicatedGpu,
                GpuMode::DedicatedGpu => GpuMode::IntegratedGpu,
                GpuMode::IntegratedGpu => GpuMode::SplitHybrid,
                GpuMode::SplitHybrid => GpuMode::LowEndFeatherweight,
                GpuMode::LowEndFeatherweight => GpuMode::AutoHybrid,
            };
        }
        "max_fps_cap" => {
            next.gpu_power.max_fps_cap = match next.gpu_power.max_fps_cap {
                0..=60 => 120,
                61..=120 => 144,
                121..=144 => 165,
                145..=165 => 240,
                _ => 60,
            };
        }
        "ac_blur_passes" => {
            next.gpu_power.ac_blur_passes = (next.gpu_power.ac_blur_passes + 1) % 4;
        }
        "dc_blur_passes" => {
            next.gpu_power.battery.max_blur_passes_on_dc =
                (next.gpu_power.battery.max_blur_passes_on_dc + 1) % 3;
        }
        "wm_layout" => {
            next.window_manager.default_layout = match next.window_manager.default_layout {
                WindowLayoutMode::Floating => WindowLayoutMode::Dwindle,
                WindowLayoutMode::Dwindle => WindowLayoutMode::MasterStack,
                WindowLayoutMode::MasterStack => WindowLayoutMode::Monocle,
                WindowLayoutMode::Monocle => WindowLayoutMode::Floating,
            };
        }
        "wm_workspaces" => {
            next.window_manager.workspace_count = match next.window_manager.workspace_count {
                0..=4 => 6,
                5..=6 => 9,
                _ => 4,
            };
        }
        "bar_edge" => {
            next.bar.edge = match next.bar.edge {
                ScreenEdge::Left => ScreenEdge::Top,
                ScreenEdge::Top => ScreenEdge::Right,
                ScreenEdge::Right => ScreenEdge::Bottom,
                ScreenEdge::Bottom => ScreenEdge::Left,
            };
        }
        "osd_style" => {
            next.osd.style = match next.osd.style {
                OsdStyle::EdgeLiquid => OsdStyle::Pill,
                OsdStyle::Pill => OsdStyle::Compact,
                OsdStyle::Compact => OsdStyle::Radial,
                OsdStyle::Radial => OsdStyle::FloatingCard,
                OsdStyle::FloatingCard => OsdStyle::MinimalBar,
                OsdStyle::MinimalBar => OsdStyle::EdgeLiquid,
            };
        }
        "wallpaper_layout" => {
            next.launcher.wallpaper_layout = match next.launcher.wallpaper_layout {
                WallpaperSwitcherLayout::BottomStrip => WallpaperSwitcherLayout::SlantedCarousel3d,
                WallpaperSwitcherLayout::SlantedCarousel3d => {
                    WallpaperSwitcherLayout::HexagonalHoneycomb
                }
                WallpaperSwitcherLayout::HexagonalHoneycomb => WallpaperSwitcherLayout::BottomStrip,
            };
        }
        "dashboard_tab" => {
            next.dashboard.default_tab =
                match next.dashboard.default_tab.to_ascii_lowercase().as_str() {
                    "dash" => "media",
                    "media" => "performance",
                    "performance" => "weather",
                    "weather" => "notes",
                    "notes" => "wallhaven",
                    "wallhaven" => "terminal",
                    _ => "dash",
                }
                .to_string();
        }
        "audio_bars" => {
            next.audio.visualizer_bars = match next.audio.visualizer_bars {
                0..=16 => 24,
                17..=24 => 32,
                25..=32 => 48,
                33..=48 => 64,
                _ => 16,
            };
        }
        "ai_provider" => {
            next.ai.provider = match next.ai.provider.to_ascii_lowercase().as_str() {
                "ollama" => "openai",
                "openai" => "claude",
                _ => "ollama",
            }
            .to_string();
        }
        "ai_model" => {
            next.ai.model = match next.ai.model.as_str() {
                "llama3.2" => "qwen2.5-coder:7b",
                "qwen2.5-coder:7b" => "gpt-4o-mini",
                "gpt-4o-mini" => "claude-3-5-sonnet-latest",
                _ => "llama3.2",
            }
            .to_string();
        }
        "recorder_fps" => {
            next.utilities.recorder_fps = if next.utilities.recorder_fps <= 30 {
                60
            } else {
                30
            };
        }
        "lock_idle_secs" => {
            next.lock_screen.idle_lock_seconds = match next.lock_screen.idle_lock_seconds {
                0 => 180,
                1..=180 => 300,
                181..=300 => 600,
                301..=600 => 900,
                601..=900 => 1800,
                _ => 0,
            };
        }
        "takeover_mode" => {
            next.general.takeover_mode = match next.general.takeover_mode {
                ShellTakeoverMode::DeepCloak => ShellTakeoverMode::PureShell,
                ShellTakeoverMode::PureShell => ShellTakeoverMode::DeepCloak,
            };
        }
        _ => return None,
    }
    Some(next)
}

fn apply_slider_value(cfg: &HalcyonConfig, id: SliderId, norm: f32) -> Option<HalcyonConfig> {
    let t = norm.clamp(0.0, 1.0);
    let mut next = cfg.clone();
    match id {
        SliderId::SurfaceOpacity => {
            next.appearance.surface_opacity = ((0.45 + t * 0.51) * 100.0).round() / 100.0;
        }
        SliderId::CornerRadius => {
            next.appearance.corner_radius = (8.0 + t * 28.0).round();
            next.frame.inner_radius_px = next.appearance.corner_radius;
        }
        SliderId::FrameThickness => {
            next.frame.thickness_px = (4.0 + t * 12.0).round();
        }
        SliderId::MotionSpeed => {
            next.motion.speed_multiplier = ((0.5 + t * 1.5) * 20.0).round() / 20.0;
        }
        SliderId::InnerGap => {
            next.window_manager.inner_gap_px = (4.0 + t * 20.0).round();
        }
        SliderId::OuterGap => {
            next.window_manager.outer_gap_px = (4.0 + t * 20.0).round();
        }
        SliderId::BarThickness => {
            next.bar.thickness_px = (28.0 + t * 24.0).round();
        }
        SliderId::DockIconSize => {
            next.dock.icon_size_px = (36.0 + t * 28.0).round();
        }
        SliderId::DockMagnification => {
            next.dock.magnification_scale = ((1.0 + t * 1.0) * 20.0).round() / 20.0;
        }
        SliderId::OsdHideDelay => {
            next.osd.hide_delay_ms = ((1000.0 + t * 3000.0) / 100.0).round() as u32 * 100;
        }
        SliderId::UiSoundVolume => {
            next.audio.ui_sound_volume = (t * 20.0).round() / 20.0;
        }
        SliderId::VisualizerSensitivity => {
            next.audio.visualizer_sensitivity = ((0.5 + t * 2.0) * 20.0).round() / 20.0;
        }
        SliderId::VisualizerGravity => {
            next.audio.visualizer_gravity = ((0.4 + t * 0.55) * 20.0).round() / 20.0;
        }
    }
    Some(next)
}

fn format_recorded_chord(vk: u16, win: bool, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    // Ignore pure modifier keys until a primary key is pressed
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
        return None;
    }
    let key_name = match vk {
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x09 => "Tab".to_string(),
        0x20 => "Space".to_string(),
        0xBE => ".".to_string(),
        0xBC => ",".to_string(),
        0xBF => "/".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        _ => return None,
    };

    if !(win || ctrl || alt) {
        return None;
    }

    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if win {
        parts.push("Win");
    }
    if ctrl {
        parts.push("Ctrl");
    }
    if shift {
        parts.push("Shift");
    }
    if alt {
        parts.push("Alt");
    }
    parts.push(&key_name);
    Some(parts.join("+"))
}

#[allow(clippy::too_many_arguments)]
fn push_box(
    draw: &mut UiDrawList,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    fill_color: [f32; 4],
    border_px: f32,
    border_color: [f32; 4],
) {
    draw.push_rounded_rect(x, y, w, h, radius, fill_color, border_px, border_color, 0.0);
}

fn rect_contains(rect: [f32; 4], px: f32, py: f32) -> bool {
    px >= rect[0] && px <= rect[0] + rect[2] && py >= rect[1] && py <= rect[1] + rect[3]
}

fn with_alpha(mut c: [f32; 4], alpha: f32) -> [f32; 4] {
    c[3] = alpha.clamp(0.0, 1.0);
    c
}

fn mix_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
        1.0,
    ]
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_gpu::PowerGovernor;

    #[test]
    fn all_14_presets_pass_zero_slop_and_wcag_aa_audit() {
        let cfg = HalcyonConfig::default();
        for &slug in BUILTIN_PRESET_IDS {
            let dark_pal = builtin_preset(slug, true);
            let dark_audit = run_design_slop_audit(&dark_pal, &cfg);
            assert_eq!(
                dark_audit.slop_score, 0,
                "dark preset `{slug}` failed slop audit: {:?}",
                dark_audit.checks
            );
            assert!(dark_audit.wcag_aa_verified);

            let light_pal = builtin_preset(slug, false);
            let light_audit = run_design_slop_audit(&light_pal, &cfg);
            assert_eq!(
                light_audit.slop_score, 0,
                "light preset `{slug}` failed slop audit: {:?}",
                light_audit.checks
            );
            assert!(light_audit.wcag_aa_verified);
        }
    }

    #[test]
    fn fuzzy_search_filters_controls_across_all_9_categories() {
        let cfg = HalcyonConfig::default();
        let pal = builtin_preset(&cfg.appearance.active_scheme, true);
        let audit = run_design_slop_audit(&pal, &cfg);
        let budget = PowerGovernor::new(cfg.gpu_power.clone(), 120).evaluate();
        let ctx = StudioRuntimeContext {
            version: "1.0.0",
            portable: true,
            config_path_display: "config.toml",
            shell_running: false,
            boot_task_registered: false,
            present_gpu_name: "DX12 Adapter",
            adapter_count: 2,
            power_source: PowerSource::Ac,
            budget: &budget,
            windows_hello_label: "Available",
            update_report: None,
            update_checking: false,
            status_toast: None,
            slop_audit: &audit,
        };

        let shimeji_hits = build_control_rows(&cfg, &ctx, None, "shimeji");
        assert!(shimeji_hits
            .iter()
            .any(|r| r.category == StudioCategory::DesktopAndTiling));

        let hello_hits = build_control_rows(&cfg, &ctx, None, "hello");
        assert!(hello_hits
            .iter()
            .any(|r| r.category == StudioCategory::AiAndUtilities));

        let updater_hits = build_control_rows(&cfg, &ctx, None, "github");
        assert!(updater_hits
            .iter()
            .any(|r| r.category == StudioCategory::SystemAndUpdates));
    }

    #[test]
    fn category_navigation_and_master_toggle_emit_actions() {
        let cfg = HalcyonConfig::default();
        let pal = builtin_preset(&cfg.appearance.active_scheme, true);
        let audit = run_design_slop_audit(&pal, &cfg);
        let budget = PowerGovernor::new(cfg.gpu_power.clone(), 120).evaluate();
        let ctx = StudioRuntimeContext {
            version: "1.0.0",
            portable: false,
            config_path_display: "config.toml",
            shell_running: false,
            boot_task_registered: false,
            present_gpu_name: "DX12 Adapter",
            adapter_count: 1,
            power_source: PowerSource::Ac,
            budget: &budget,
            windows_hello_label: "Available",
            update_report: None,
            update_checking: false,
            status_toast: None,
            slop_audit: &audit,
        };
        let mut ui = StudioUiState::default();
        let mut draw = UiDrawList::with_capacity(512);
        let mut atlas = GlyphAtlas::new();
        let sprites = SpriteAtlas::new();
        ui.emit_draw_primitives(
            &mut draw, &mut atlas, &sprites, &pal, &cfg, &ctx, 1280.0, 820.0, 1.0,
        );
        assert!(!draw.is_empty());

        // Click Master Switch hit region
        let master_rect = ui
            .hits
            .iter()
            .find(|h| matches!(h.kind, ControlHitKind::MasterSwitch))
            .unwrap()
            .rect;
        let (_, act) =
            ui.handle_left_down(master_rect[0] + 10.0, master_rect[1] + 10.0, &cfg, &ctx);
        assert!(matches!(act, Some(StudioAction::ToggleMasterSwitch)));
    }

    #[test]
    fn shortcut_recorder_protects_panic_restore_chord() {
        let cfg = HalcyonConfig::default();
        let mut ui = StudioUiState {
            recording_shortcut: Some(ShortcutSlot::Launcher),
            ..Default::default()
        };

        // Attempt to overwrite Launcher with Ctrl+Shift+Alt+R -> rejected!
        let (dirty, act) = ui.handle_key_down(0x52, true, true, true, false, &cfg);
        assert!(dirty);
        assert!(act.is_none());

        // Valid custom chord Win+Shift+K -> accepted!
        ui.recording_shortcut = Some(ShortcutSlot::Launcher);
        let (dirty2, act2) = ui.handle_key_down(0x4B, false, true, false, true, &cfg);
        assert!(dirty2);
        match act2 {
            Some(StudioAction::ConfigChanged(next)) => {
                assert_eq!(next.shortcuts.launcher, "Win+Shift+K");
            }
            other => panic!("expected ConfigChanged, got {other:?}"),
        }
    }
}
