//! Morphing Command Launcher (`Command / Inspect` archetype) triggered by `Win`, `Win+S`,
//! 3-Finger Precision Touchpad Tap, `Win+V` (Clipboard), `Win+Shift+V` (Symbols/Emoji),
//! and `Win+X` (**3-Layout Wallpaper Switcher**: `BottomStrip`, `SlantedCarousel3d`, `HexagonalHoneycomb`).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use halcyon_config::{LauncherConfig, OsdStyle, WallpaperSwitcherLayout};
use halcyon_gpu::{RenderBudget, ShadowQuality};
use halcyon_services::{
    evaluate_math_expression, fuzzy_score, search_emoji_catalog, MathEvalResult,
};
use halcyon_theme::{builtin_preset, HalcyonPalette, BUILTIN_PRESET_IDS};

use crate::dock::DockWindowSnapshot;
use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Active operational mode of the Command Launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherMode {
    Unified,
    Commands,
    Calculator,
    Clipboard,
    Emoji,
    Wallpapers,
    Windows,
}

impl LauncherMode {
    /// Human-readable chip label for mode switching.
    #[must_use]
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

    /// Uniform-stroke geometric vector icon for this mode.
    #[must_use]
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
}

/// Application item displayed inside the Launcher search list and Favorites rail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherAppItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub target: String,
    pub pinned: bool,
}

/// Clipboard item displayed in `cb:` / `Win+V` mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherClipboardItem {
    pub id: u64,
    pub preview: String,
    pub full_text: String,
    pub char_count: usize,
    pub pinned: bool,
}

/// Wallpaper or color-scheme candidate displayed inside the 3-Layout Wallpaper Switcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallpaperCandidate {
    pub name: String,
    pub category: String,
    pub path: Option<PathBuf>,
    pub scheme_slug: Option<String>,
    pub is_animated: bool,
    /// Three OKLCH preview swatch colors `[primary, secondary, tertiary]` in RGBA.
    pub swatches: [[f32; 4]; 3],
}

/// Built-in shell actions executable via `>` prefix inside the Command Launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherShellCommand {
    OpenStudio,
    OpenDashboard,
    OpenTerminalTab,
    CycleGpuMode,
    CycleWindowLayout,
    ToggleKeepAwake,
    ToggleDarkMode,
    CycleOsdStyle,
    CycleWallpaperLayout,
    RegionScreenshot,
    RegionOcr,
    ColorPicker,
    LockSession,
    ReloadConfig,
    PanicRestore,
}

/// Action emitted back to `halcyon-shell` when the user confirms a Launcher selection.
#[derive(Debug, Clone, PartialEq)]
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

#[derive(Debug, Clone)]
struct RenderedResultRow {
    title: String,
    subtitle: String,
    badge: String,
    icon: VectorIcon,
    swatches: Option<[[f32; 4]; 3]>,
    action: LauncherAction,
    rect: [f32; 4],
}

#[derive(Debug, Clone)]
struct ModePillRect {
    mode: LauncherMode,
    rect: [f32; 4],
}

#[derive(Debug, Clone)]
struct LayoutButtonRect {
    layout: WallpaperSwitcherLayout,
    rect: [f32; 4],
}

/// Data context supplied by `halcyon-shell` for Launcher search & rendering.
pub struct LauncherDataContext<'a> {
    pub apps: &'a [LauncherAppItem],
    pub clipboard: &'a [LauncherClipboardItem],
    pub wallpapers: &'a [WallpaperCandidate],
    pub windows: &'a [DockWindowSnapshot],
}

/// Stateful Command Launcher + 3-Layout Wallpaper Switcher drawer.
#[derive(Debug, Clone)]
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

impl Default for LauncherState {
    fn default() -> Self {
        Self::new()
    }
}

impl LauncherState {
    /// Creates a closed Command Launcher state.
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: false,
            detached: false,
            mode: LauncherMode::Unified,
            query: String::new(),
            selected_index: 0,
            wallpaper_filter: "All".to_string(),
            open_spring: Spring1D::new(0.0, 340.0, 29.0),
            drawer_rect: [0.0; 4],
            last_opened_at: None,
            cached_rows: Vec::new(),
            cached_mode_pills: Vec::new(),
            cached_wp_layout_btns: Vec::new(),
            cached_math: None,
        }
    }

    /// Returns `true` when the Launcher is logically open and capturing keyboard input.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Returns `true` when the Launcher should still be drawn (including closing animation).
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.open || self.open_spring.value > 0.015
    }

    /// Opens the Launcher in `mode` (idempotent within a `180ms` deduplication window to
    /// prevent double-toggle when Windows synthesizes `Win+S` alongside a 3-finger tap).
    pub fn open_mode(&mut self, mode: LauncherMode, now: Instant) {
        self.open = true;
        self.mode = mode;
        self.selected_index = 0;
        self.query = match mode {
            LauncherMode::Commands => ">".to_string(),
            LauncherMode::Calculator => "=".to_string(),
            LauncherMode::Clipboard => "cb:".to_string(),
            LauncherMode::Emoji => ":".to_string(),
            LauncherMode::Wallpapers => "wp:".to_string(),
            LauncherMode::Windows => "win:".to_string(),
            LauncherMode::Unified => String::new(),
        };
        self.open_spring.set_target(1.0);
        self.last_opened_at = Some(now);
    }

    /// Opens `Unified` search idempotently if opened `< 180ms` ago, otherwise toggles open/closed.
    pub fn toggle_or_dedup_open(&mut self, mode: LauncherMode, now: Instant) {
        if self.open {
            if let Some(opened_at) = self.last_opened_at {
                if now.saturating_duration_since(opened_at) < Duration::from_millis(180) {
                    // Deduplicate simultaneous 3-finger tap + synthesized Win+S.
                    return;
                }
            }
            if self.mode == mode {
                self.close();
            } else {
                self.open_mode(mode, now);
            }
        } else {
            self.open_mode(mode, now);
        }
    }

    /// Closes the Launcher cleanly with spring retraction.
    pub fn close(&mut self) {
        self.open = false;
        self.open_spring.set_target(0.0);
    }

    /// Appends a typed character to the query and updates prefix mode routing immediately.
    pub fn push_char(&mut self, ch: char) {
        if !self.open {
            return;
        }
        self.query.push(ch);
        self.sync_mode_from_query_prefix();
        self.selected_index = 0;
    }

    /// Handles special navigation and editing virtual keys (`VK_ESCAPE`, `VK_RETURN`, `VK_BACK`, arrows, `Tab`).
    pub fn handle_key_down(
        &mut self,
        vk: u16,
        ctrl: bool,
        clipboard_top: Option<&str>,
    ) -> Option<LauncherAction> {
        if !self.open {
            return None;
        }
        match vk {
            0x1B => {
                // VK_ESCAPE
                self.close();
                Some(LauncherAction::Close)
            }
            0x08 => {
                // VK_BACK
                if ctrl {
                    self.query.clear();
                } else {
                    self.query.pop();
                }
                self.sync_mode_from_query_prefix();
                self.selected_index = 0;
                None
            }
            0x26 | 0x25 => {
                // VK_UP / VK_LEFT
                if !self.cached_rows.is_empty() {
                    self.selected_index = if self.selected_index == 0 {
                        self.cached_rows.len() - 1
                    } else {
                        self.selected_index - 1
                    };
                }
                None
            }
            0x28 | 0x27 => {
                // VK_DOWN / VK_RIGHT
                if !self.cached_rows.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.cached_rows.len();
                }
                None
            }
            0x09 => {
                // VK_TAB cycles modes cleanly
                let next = match self.mode {
                    LauncherMode::Unified => LauncherMode::Commands,
                    LauncherMode::Commands => LauncherMode::Calculator,
                    LauncherMode::Calculator => LauncherMode::Clipboard,
                    LauncherMode::Clipboard => LauncherMode::Emoji,
                    LauncherMode::Emoji => LauncherMode::Wallpapers,
                    LauncherMode::Wallpapers => LauncherMode::Windows,
                    LauncherMode::Windows => LauncherMode::Unified,
                };
                self.open_mode(next, Instant::now());
                None
            }
            0x0D => {
                // VK_RETURN activates selected row or math result
                if let Some(row) = self.cached_rows.get(self.selected_index) {
                    let act = row.action.clone();
                    if !matches!(act, LauncherAction::SetWallpaperLayout(_)) {
                        self.close();
                    }
                    return Some(act);
                }
                if let Some(math) = &self.cached_math {
                    let text = math.formatted_primary.clone();
                    self.close();
                    return Some(LauncherAction::CopyToClipboard(text));
                }
                None
            }
            0x56 if ctrl => {
                // Ctrl+V paste into search query
                if let Some(clip) = clipboard_top {
                    if let Some(first_line) = clip.lines().next() {
                        self.query.push_str(first_line.trim());
                        self.sync_mode_from_query_prefix();
                        self.selected_index = 0;
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn sync_mode_from_query_prefix(&mut self) {
        let q = self.query.trim_start();
        if q.starts_with('>') {
            self.mode = LauncherMode::Commands;
        } else if q.starts_with('=') {
            self.mode = LauncherMode::Calculator;
        } else if q.starts_with("cb:") {
            self.mode = LauncherMode::Clipboard;
        } else if q.starts_with("wp:") {
            self.mode = LauncherMode::Wallpapers;
        } else if q.starts_with("win:") {
            self.mode = LauncherMode::Windows;
        } else if q.starts_with(':') {
            self.mode = LauncherMode::Emoji;
        } else if self.query.is_empty() && self.mode != LauncherMode::Wallpapers {
            self.mode = LauncherMode::Unified;
        }
    }

    /// Advances open/close spring and recomputes responsive drawer bounds & filtered results.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_and_layout(
        &mut self,
        dt_secs: f32,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        config: &LauncherConfig,
        frame_border_px: f32,
        bottom_edge_inset: f32,
        data: &LauncherDataContext<'_>,
    ) -> bool {
        let animating = self.open_spring.step(dt_secs);
        let scale = dpi_scale.clamp(1.0, 4.0);
        let reveal = self.open_spring.value.clamp(0.0, 1.0);

        let is_wallpapers = self.mode == LauncherMode::Wallpapers;
        let base_w = if is_wallpapers {
            match config.wallpaper_layout {
                WallpaperSwitcherLayout::BottomStrip => 920.0,
                WallpaperSwitcherLayout::SlantedCarousel3d => 860.0,
                WallpaperSwitcherLayout::HexagonalHoneycomb => 800.0,
            }
        } else {
            640.0
        };
        let target_w = (base_w * scale).min(screen_w - 48.0 * scale).max(320.0);
        let target_h = if is_wallpapers {
            match config.wallpaper_layout {
                WallpaperSwitcherLayout::BottomStrip => 330.0 * scale,
                WallpaperSwitcherLayout::SlantedCarousel3d => 380.0 * scale,
                WallpaperSwitcherLayout::HexagonalHoneycomb => 440.0 * scale,
            }
        } else {
            468.0 * scale
        }
        .min(screen_h - 120.0 * scale);

        let cur_w = target_w * (0.86 + 0.14 * reveal);
        let cur_h = target_h * reveal.max(0.01);
        let x = (screen_w - cur_w) * 0.5;
        let anchor_bottom = screen_h - (frame_border_px * scale).max(bottom_edge_inset);
        let y = if self.detached {
            (screen_h - target_h) * 0.5 + (1.0 - reveal) * 28.0 * scale
        } else {
            anchor_bottom - cur_h
        };
        self.drawer_rect = [x, y, cur_w, cur_h];

        if self.is_rendered() {
            self.rebuild_results(config, scale, data);
        } else {
            self.cached_rows.clear();
            self.cached_mode_pills.clear();
            self.cached_wp_layout_btns.clear();
            self.cached_math = None;
        }

        animating
    }

    fn rebuild_results(
        &mut self,
        config: &LauncherConfig,
        scale: f32,
        data: &LauncherDataContext<'_>,
    ) {
        self.cached_rows.clear();
        self.cached_mode_pills.clear();
        self.cached_wp_layout_btns.clear();
        self.cached_math = None;

        let [dx, dy, dw, dh] = self.drawer_rect;
        let pad = 16.0 * scale;

        // Mode switcher pills row right below the search bar.
        let modes = [
            LauncherMode::Unified,
            LauncherMode::Commands,
            LauncherMode::Calculator,
            LauncherMode::Clipboard,
            LauncherMode::Emoji,
            LauncherMode::Wallpapers,
            LauncherMode::Windows,
        ];
        let pill_y = dy + 64.0 * scale;
        let pill_h = 26.0 * scale;
        let mut px = dx + pad;
        for m in modes {
            let pw = (m.label().len() as f32 * 7.2 + 28.0) * scale;
            if px + pw <= dx + dw - pad {
                self.cached_mode_pills.push(ModePillRect {
                    mode: m,
                    rect: [px, pill_y, pw, pill_h],
                });
                px += pw + 6.0 * scale;
            }
        }

        // Inline math calculation in both Unified and Calculator modes.
        let raw_q = self.query.trim();
        let math_candidate = raw_q.strip_prefix('=').unwrap_or(raw_q).trim();
        if config.enable_math_qalculator
            && (self.mode == LauncherMode::Calculator
                || (self.mode == LauncherMode::Unified
                    && !math_candidate.is_empty()
                    && math_candidate.chars().any(|c| c.is_ascii_digit())))
        {
            self.cached_math = evaluate_math_expression(math_candidate);
        }

        let content_top = dy + 102.0 * scale;
        let content_w = (dw - pad * 2.0).max(120.0);

        match self.mode {
            LauncherMode::Unified => {
                if let Some(math) = &self.cached_math {
                    let sub = match (&math.hex_repr, &math.binary_repr) {
                        (Some(h), Some(b)) => format!("Hex {h}  |  Bin {b}  (Enter to copy)"),
                        (Some(h), None) => format!("Hex {h}  (Enter to copy)"),
                        _ => "Instant Calculator Result  (Enter to copy)".to_string(),
                    };
                    self.cached_rows.push(RenderedResultRow {
                        title: format!("= {}", math.formatted_primary),
                        subtitle: sub,
                        badge: "CALC".to_string(),
                        icon: VectorIcon::Calculator,
                        swatches: None,
                        action: LauncherAction::CopyToClipboard(math.formatted_primary.clone()),
                        rect: [0.0; 4],
                    });
                }

                let mut scored: Vec<(i32, &LauncherAppItem)> = data
                    .apps
                    .iter()
                    .filter_map(|app| {
                        let s = if raw_q.is_empty() {
                            if app.pinned && config.show_favorites_rail {
                                100
                            } else {
                                10
                            }
                        } else if config.fuzzy_matching {
                            fuzzy_score(raw_q, &app.name)
                                .or_else(|| fuzzy_score(raw_q, &app.category).map(|v| v - 25))?
                        } else if app
                            .name
                            .to_ascii_lowercase()
                            .contains(&raw_q.to_ascii_lowercase())
                        {
                            50
                        } else {
                            return None;
                        };
                        Some((s, app))
                    })
                    .collect();
                scored.sort_by_key(|a| std::cmp::Reverse(a.0));

                for (_, app) in scored.into_iter().take(7) {
                    self.cached_rows.push(RenderedResultRow {
                        title: app.name.clone(),
                        subtitle: app.category.clone(),
                        badge: if app.pinned { "PIN" } else { "APP" }.to_string(),
                        icon: VectorIcon::HalcyonLogo,
                        swatches: None,
                        action: LauncherAction::LaunchAppTarget(app.target.clone()),
                        rect: [0.0; 4],
                    });
                }
            }
            LauncherMode::Commands => {
                let q = raw_q.strip_prefix('>').unwrap_or(raw_q).trim();
                let builtins: [(&str, &str, VectorIcon, LauncherAction); 15] = [
                    (
                        "Open Halcyon Studio",
                        "Launch 9-category Liquid Quartz Control Center & 1-Tap Master Switch",
                        VectorIcon::HalcyonLogo,
                        LauncherAction::RunShellCommand(LauncherShellCommand::OpenStudio),
                    ),
                    (
                        "Open Top Dashboard",
                        "Dash, Media, Performance, Weather, Notes, Terminal",
                        VectorIcon::Calendar,
                        LauncherAction::RunShellCommand(LauncherShellCommand::OpenDashboard),
                    ),
                    (
                        "Open Developer Terminal (ConPTY)",
                        "Launch interactive PowerShell inside Top Dashboard",
                        VectorIcon::Terminal,
                        LauncherAction::RunShellCommand(LauncherShellCommand::OpenTerminalTab),
                    ),
                    (
                        "Region Screenshot (Win+Shift+S)",
                        "Snap window or drag region to PNG & clipboard",
                        VectorIcon::ScreenCapture,
                        LauncherAction::RunShellCommand(LauncherShellCommand::RegionScreenshot),
                    ),
                    (
                        "Windows Native OCR (Win+Shift+D)",
                        "Extract text from any screen region via Windows.Media.Ocr",
                        VectorIcon::OcrText,
                        LauncherAction::RunShellCommand(LauncherShellCommand::RegionOcr),
                    ),
                    (
                        "Color Picker Loupe (Win+Shift+C)",
                        "Sample pixel HEX, RGB, and OKLCH with live magnifier",
                        VectorIcon::Eyedropper,
                        LauncherAction::RunShellCommand(LauncherShellCommand::ColorPicker),
                    ),
                    (
                        "Lock Session (Windows Hello)",
                        "Open Halcyon 3-Column Frosted Lock Screen",
                        VectorIcon::Lock,
                        LauncherAction::RunShellCommand(LauncherShellCommand::LockSession),
                    ),
                    (
                        "Cycle GPU Render Mode",
                        "AutoHybrid -> dGPU -> iGPU -> Split -> LowEnd",
                        VectorIcon::Gpu,
                        LauncherAction::RunShellCommand(LauncherShellCommand::CycleGpuMode),
                    ),
                    (
                        "Cycle Window Tiling Layout",
                        "Floating -> Dwindle -> MasterStack -> Monocle",
                        VectorIcon::LayoutTiling,
                        LauncherAction::RunShellCommand(LauncherShellCommand::CycleWindowLayout),
                    ),
                    (
                        "Cycle OSD Visual Style",
                        "EdgeLiquid -> Pill -> Compact -> Radial -> Card -> Minimal",
                        VectorIcon::VolumeHigh,
                        LauncherAction::RunShellCommand(LauncherShellCommand::CycleOsdStyle),
                    ),
                    (
                        "Cycle Wallpaper Switcher Layout",
                        "BottomStrip -> SlantedCarousel3d -> HexagonalHoneycomb",
                        VectorIcon::Wallpaper,
                        LauncherAction::RunShellCommand(LauncherShellCommand::CycleWallpaperLayout),
                    ),
                    (
                        "Toggle Keep Awake (Caffeine)",
                        "Prevent Windows sleep & screen dim",
                        VectorIcon::KeepAwakeCup,
                        LauncherAction::RunShellCommand(LauncherShellCommand::ToggleKeepAwake),
                    ),
                    (
                        "Toggle Dark / Light Quartz Theme",
                        "Switch Halcyon Liquid Quartz luminance mode",
                        VectorIcon::Palette,
                        LauncherAction::RunShellCommand(LauncherShellCommand::ToggleDarkMode),
                    ),
                    (
                        "Reload config.toml",
                        "Hot-reload configuration and theme palette",
                        VectorIcon::Shortcuts,
                        LauncherAction::RunShellCommand(LauncherShellCommand::ReloadConfig),
                    ),
                    (
                        "Emergency Panic Restore (Ctrl+Shift+Alt+R)",
                        "Restore stock Windows 11 taskbar and exit Halcyon",
                        VectorIcon::Power,
                        LauncherAction::RunShellCommand(LauncherShellCommand::PanicRestore),
                    ),
                ];
                for (title, sub, icon, act) in builtins {
                    if q.is_empty()
                        || fuzzy_score(q, title).is_some()
                        || fuzzy_score(q, sub).is_some()
                    {
                        self.cached_rows.push(RenderedResultRow {
                            title: title.to_string(),
                            subtitle: sub.to_string(),
                            badge: "CMD".to_string(),
                            icon,
                            swatches: None,
                            action: act,
                            rect: [0.0; 4],
                        });
                    }
                }
            }
            LauncherMode::Calculator => {
                if let Some(math) = &self.cached_math {
                    self.cached_rows.push(RenderedResultRow {
                        title: math.formatted_primary.clone(),
                        subtitle: format!("Copy `{}` to Windows Clipboard", math.formatted_primary),
                        badge: "DEC".to_string(),
                        icon: VectorIcon::Copy,
                        swatches: None,
                        action: LauncherAction::CopyToClipboard(math.formatted_primary.clone()),
                        rect: [0.0; 4],
                    });
                    if let Some(hex) = &math.hex_repr {
                        self.cached_rows.push(RenderedResultRow {
                            title: hex.clone(),
                            subtitle: "Hexadecimal representation (Enter to copy)".to_string(),
                            badge: "HEX".to_string(),
                            icon: VectorIcon::Calculator,
                            swatches: None,
                            action: LauncherAction::CopyToClipboard(hex.clone()),
                            rect: [0.0; 4],
                        });
                    }
                    if let Some(bin) = &math.binary_repr {
                        self.cached_rows.push(RenderedResultRow {
                            title: bin.clone(),
                            subtitle: "Binary representation (Enter to copy)".to_string(),
                            badge: "BIN".to_string(),
                            icon: VectorIcon::Calculator,
                            swatches: None,
                            action: LauncherAction::CopyToClipboard(bin.clone()),
                            rect: [0.0; 4],
                        });
                    }
                }
            }
            LauncherMode::Clipboard => {
                let q = raw_q.strip_prefix("cb:").unwrap_or(raw_q).trim();
                for clip in data
                    .clipboard
                    .iter()
                    .take(config.max_clipboard_entries.min(12))
                {
                    if q.is_empty() || fuzzy_score(q, &clip.preview).is_some() {
                        self.cached_rows.push(RenderedResultRow {
                            title: clip.preview.clone(),
                            subtitle: format!("{} chars  (Enter to copy)", clip.char_count),
                            badge: if clip.pinned { "PIN" } else { "CLIP" }.to_string(),
                            icon: VectorIcon::Clipboard,
                            swatches: None,
                            action: LauncherAction::CopyToClipboard(clip.full_text.clone()),
                            rect: [0.0; 4],
                        });
                    }
                }
            }
            LauncherMode::Emoji => {
                let q = raw_q.strip_prefix(':').unwrap_or(raw_q).trim();
                for entry in search_emoji_catalog(q, 8) {
                    self.cached_rows.push(RenderedResultRow {
                        title: format!("{}   :{}", entry.name, entry.shortcode),
                        subtitle: format!(
                            "Category: {}  |  Glyph: {} (Enter to copy)",
                            entry.category, entry.glyph
                        ),
                        badge: entry.glyph.to_string(),
                        icon: VectorIcon::Sparkles,
                        swatches: None,
                        action: LauncherAction::CopyToClipboard(entry.glyph.to_string()),
                        rect: [0.0; 4],
                    });
                }
            }
            LauncherMode::Windows => {
                let q = raw_q.strip_prefix("win:").unwrap_or(raw_q).trim();
                for win in data.windows {
                    if q.is_empty()
                        || fuzzy_score(q, &win.title).is_some()
                        || fuzzy_score(q, &win.app_id).is_some()
                    {
                        self.cached_rows.push(RenderedResultRow {
                            title: win.title.clone(),
                            subtitle: win.app_id.clone(),
                            badge: if win.is_focused {
                                "ACTIVE"
                            } else if win.is_minimized {
                                "MIN"
                            } else {
                                "WIN"
                            }
                            .to_string(),
                            icon: VectorIcon::LayoutFloating,
                            swatches: None,
                            action: LauncherAction::ActivateWindow(win.hwnd_id),
                            rect: [0.0; 4],
                        });
                    }
                }
            }
            LauncherMode::Wallpapers => {
                let q = raw_q.strip_prefix("wp:").unwrap_or(raw_q).trim();
                // Layout switcher toolbar buttons for all 3 Wallpaper Switcher layouts
                let layouts = [
                    (WallpaperSwitcherLayout::BottomStrip, "Strip"),
                    (WallpaperSwitcherLayout::SlantedCarousel3d, "3D Carousel"),
                    (WallpaperSwitcherLayout::HexagonalHoneycomb, "Honeycomb"),
                ];
                let mut lx = dx + dw - pad;
                for (lay, label) in layouts.into_iter().rev() {
                    let bw = (label.len() as f32 * 7.2 + 20.0) * scale;
                    lx -= bw;
                    self.cached_wp_layout_btns.push(LayoutButtonRect {
                        layout: lay,
                        rect: [lx, pill_y, bw, pill_h],
                    });
                    lx -= 6.0 * scale;
                }

                // Combine local discovered wallpapers + 14 built-in studio schemes
                for wp in data.wallpapers {
                    if q.is_empty() || fuzzy_score(q, &wp.name).is_some() {
                        self.cached_rows.push(RenderedResultRow {
                            title: wp.name.clone(),
                            subtitle: wp.category.clone(),
                            badge: if wp.is_animated { "ANIM" } else { "IMG" }.to_string(),
                            icon: VectorIcon::Wallpaper,
                            swatches: Some(wp.swatches),
                            action: LauncherAction::ApplyWallpaper {
                                path: wp.path.clone(),
                                scheme_slug: wp.scheme_slug.clone(),
                            },
                            rect: [0.0; 4],
                        });
                    }
                }
                for &slug in BUILTIN_PRESET_IDS {
                    let pal = builtin_preset(slug, true);
                    if q.is_empty()
                        || fuzzy_score(q, &pal.name).is_some()
                        || fuzzy_score(q, slug).is_some()
                    {
                        self.cached_rows.push(RenderedResultRow {
                            title: pal.name,
                            subtitle: format!("Studio Preset ({slug})"),
                            badge: "THEME".to_string(),
                            icon: VectorIcon::Palette,
                            swatches: Some([
                                pal.primary.to_f32_array(),
                                pal.secondary.to_f32_array(),
                                pal.tertiary.to_f32_array(),
                            ]),
                            action: LauncherAction::ApplyWallpaper {
                                path: None,
                                scheme_slug: Some(slug.to_string()),
                            },
                            rect: [0.0; 4],
                        });
                    }
                }
            }
        }

        if self.selected_index >= self.cached_rows.len() {
            self.selected_index = self.cached_rows.len().saturating_sub(1);
        }

        // Assign hit-testable rects based on mode & layout.
        if self.mode == LauncherMode::Wallpapers {
            self.assign_wallpaper_layout_rects(
                config.wallpaper_layout,
                dx + pad,
                content_top,
                content_w,
                dh - (content_top - dy) - pad,
                scale,
            );
        } else if self.mode == LauncherMode::Windows && config.window_switcher_grid {
            let cols = 2usize;
            let gap = 10.0 * scale;
            let tile_w = (content_w - gap) / cols as f32;
            let tile_h = 68.0 * scale;
            for (idx, row) in self.cached_rows.iter_mut().take(8).enumerate() {
                let c = idx % cols;
                let r = idx / cols;
                row.rect = [
                    dx + pad + c as f32 * (tile_w + gap),
                    content_top + r as f32 * (tile_h + gap),
                    tile_w,
                    tile_h,
                ];
            }
        } else {
            let row_h = 46.0 * scale;
            let gap = 6.0 * scale;
            for (idx, row) in self.cached_rows.iter_mut().take(7).enumerate() {
                row.rect = [
                    dx + pad,
                    content_top + idx as f32 * (row_h + gap),
                    content_w,
                    row_h,
                ];
            }
        }
    }

    fn assign_wallpaper_layout_rects(
        &mut self,
        layout: WallpaperSwitcherLayout,
        ox: f32,
        oy: f32,
        area_w: f32,
        area_h: f32,
        scale: f32,
    ) {
        let total = self.cached_rows.len();
        if total == 0 {
            return;
        }
        let sel = self.selected_index.min(total - 1);

        match layout {
            WallpaperSwitcherLayout::BottomStrip => {
                // Odd-count centered strip (`5` visible cards) matching Caelestia WallpaperList.qml
                let visible = 5usize.min(total);
                let half = visible / 2;
                let start = sel.saturating_sub(half).min(total.saturating_sub(visible));
                let gap = 12.0 * scale;
                let card_w = ((area_w - gap * (visible.saturating_sub(1) as f32)) / visible as f32)
                    .min(180.0 * scale);
                let strip_w = card_w * visible as f32 + gap * (visible.saturating_sub(1) as f32);
                let base_x = ox + (area_w - strip_w) * 0.5;

                for (slot, row) in self.cached_rows.iter_mut().enumerate() {
                    if slot >= start && slot < start + visible {
                        let k = slot - start;
                        let is_focus = slot == sel;
                        let h = if is_focus {
                            area_h.min(176.0 * scale)
                        } else {
                            area_h.min(148.0 * scale)
                        };
                        let y = oy + (area_h - h) * 0.5;
                        row.rect = [base_x + k as f32 * (card_w + gap), y, card_w, h];
                    } else {
                        row.rect = [0.0; 4];
                    }
                }
            }
            WallpaperSwitcherLayout::SlantedCarousel3d => {
                // Depth-stepped 3D perspective carousel cards scaling outward from the center focal card
                let center_x = ox + area_w * 0.5;
                let center_y = oy + area_h * 0.5;
                let focal_w = (230.0 * scale).min(area_w * 0.34);
                let focal_h = (210.0 * scale).min(area_h * 0.86);

                for (idx, row) in self.cached_rows.iter_mut().enumerate() {
                    let rel = idx as isize - sel as isize;
                    if rel.abs() > 2 {
                        row.rect = [0.0; 4];
                        continue;
                    }
                    let dist = rel.abs() as f32;
                    let depth_scale = (1.0 - dist * 0.18).max(0.55);
                    let w = focal_w * depth_scale;
                    let h = focal_h * depth_scale;
                    let cx = center_x + rel as f32 * (focal_w * 0.72);
                    let cy = center_y + dist * 12.0 * scale;
                    row.rect = [cx - w * 0.5, cy - h * 0.5, w, h];
                }
            }
            WallpaperSwitcherLayout::HexagonalHoneycomb => {
                // Staggered offset honeycomb grid (`even/odd` row `0.5 * pitch` shift)
                let cols = 4usize;
                let gap = 10.0 * scale;
                let hex_w = ((area_w - gap * cols as f32) / (cols as f32 + 0.5)).min(158.0 * scale);
                let hex_h = (92.0 * scale).min(area_h * 0.31);
                let pitch_x = hex_w + gap;
                let pitch_y = hex_h + gap * 0.8;

                for (idx, row) in self.cached_rows.iter_mut().take(12).enumerate() {
                    let r = idx / cols;
                    let c = idx % cols;
                    let stagger = if r % 2 == 1 { pitch_x * 0.5 } else { 0.0 };
                    let x = ox + stagger + c as f32 * pitch_x;
                    let y = oy + r as f32 * pitch_y;
                    if x + hex_w <= ox + area_w + 2.0 && y + hex_h <= oy + area_h + 2.0 {
                        row.rect = [x, y, hex_w, hex_h];
                    } else {
                        row.rect = [0.0; 4];
                    }
                }
            }
        }
    }

    /// Updates hovered selection when pointer moves over Launcher rows/cards.
    pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool {
        if !self.open {
            return false;
        }
        for (idx, row) in self.cached_rows.iter().enumerate() {
            let [x, y, w, h] = row.rect;
            if w > 0.0 && h > 0.0 && px >= x && px <= x + w && py >= y && py <= y + h {
                if self.selected_index != idx {
                    self.selected_index = idx;
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// Handles mouse wheel scrubbing across Launcher items or Wallpaper Switcher cards.
    pub fn handle_wheel(&mut self, px: f32, py: f32, delta_y: f32) -> bool {
        if !self.open || !self.contains_point(px, py) || self.cached_rows.is_empty() {
            return false;
        }
        if delta_y > 0.0 {
            self.selected_index = self.selected_index.saturating_sub(1);
        } else if delta_y < 0.0 {
            self.selected_index = (self.selected_index + 1).min(self.cached_rows.len() - 1);
        }
        true
    }

    /// Handles left-clicks on mode tabs, wallpaper layout switchers, result rows, or outside-click dismiss.
    pub fn handle_left_click(&mut self, px: f32, py: f32, now: Instant) -> Option<LauncherAction> {
        if !self.open {
            return None;
        }
        if !self.contains_point(px, py) {
            self.close();
            return Some(LauncherAction::Close);
        }

        for pill in &self.cached_mode_pills {
            let [x, y, w, h] = pill.rect;
            if px >= x && px <= x + w && py >= y && py <= y + h {
                let target_mode = pill.mode;
                self.open_mode(target_mode, now);
                return None;
            }
        }

        for btn in &self.cached_wp_layout_btns {
            let [x, y, w, h] = btn.rect;
            if px >= x && px <= x + w && py >= y && py <= y + h {
                return Some(LauncherAction::SetWallpaperLayout(btn.layout));
            }
        }

        for row in &self.cached_rows {
            let [x, y, w, h] = row.rect;
            if w > 0.0 && h > 0.0 && px >= x && px <= x + w && py >= y && py <= y + h {
                let act = row.action.clone();
                self.close();
                return Some(act);
            }
        }

        None
    }

    /// Returns `true` when `(px, py)` lies inside the Launcher drawer bounds.
    #[must_use]
    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        let [x, y, w, h] = self.drawer_rect;
        self.is_rendered() && px >= x && px <= x + w && py >= y && py <= y + h
    }

    /// Feeds the extruding Launcher drawer into `liquid_frame.wgsl` + `WM_NCHITTEST` SDF hit testing.
    pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>) {
        if !self.is_rendered() {
            return;
        }
        let scale = dpi_scale.clamp(1.0, 4.0);
        let [x, y, w, h] = self.drawer_rect;
        let r = 22.0 * scale;
        let radii = if self.detached {
            [r, r, r, r]
        } else {
            // Extruding upward from bottom bezel: rounded top-right & top-left, flush bottom fillets
            [r, 0.0, 0.0, r]
        };
        out.push(HitRect {
            center_x: x + w * 0.5,
            center_y: y + h * 0.5,
            half_w: w * 0.5,
            half_h: h * 0.5,
            radii,
        });
    }

    /// Emits all instanced primitives for the Command Launcher & 3-Layout Wallpaper Switcher.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &LauncherConfig,
        dpi_scale: f32,
    ) {
        self.emit_draw_primitives_with_sprites(
            draw, atlas, None, palette, budget, config, dpi_scale,
        );
    }

    /// Emits Command Launcher primitives using native Win32 RGBA app icons from `sprites` when available.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives_with_sprites(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: Option<&SpriteAtlas>,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &LauncherConfig,
        dpi_scale: f32,
    ) {
        if !self.is_rendered() {
            return;
        }

        let scale = dpi_scale.clamp(1.0, 4.0);
        let alpha = self.open_spring.value.clamp(0.0, 1.0);
        let [dx, dy, dw, _dh] = self.drawer_rect;
        let pad = 16.0 * scale;

        let fg = with_alpha(palette.on_surface.to_f32_array(), alpha);
        let fg_muted = with_alpha(palette.on_surface_variant.to_f32_array(), alpha);
        let primary = with_alpha(palette.primary.to_f32_array(), alpha);
        let primary_ctr = with_alpha(palette.primary_container.to_f32_array(), 0.85 * alpha);
        let on_primary_ctr = with_alpha(palette.on_primary_container.to_f32_array(), alpha);
        let surf_low = with_alpha(palette.surface_container_low.to_f32_array(), 0.92 * alpha);
        let surf_hi = with_alpha(palette.surface_container_high.to_f32_array(), 0.94 * alpha);
        let outline = with_alpha(palette.outline_variant.to_f32_array(), 0.85 * alpha);
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 10.0 * scale,
        };

        // 1. Search input capsule (`Command / Inspect` hero bar)
        let input_h = 40.0 * scale;
        draw.push_rounded_rect(
            dx + pad,
            dy + 14.0 * scale,
            dw - pad * 2.0,
            input_h,
            14.0 * scale,
            surf_low,
            1.0,
            with_alpha(palette.primary.to_f32_array(), 0.55 * alpha),
            shadow * 0.5,
        );
        atlas.push_icon(
            draw,
            self.mode.icon(),
            dx + pad + 12.0 * scale,
            dy + 14.0 * scale + (input_h - 18.0 * scale) * 0.5,
            18.0 * scale,
            primary,
        );
        let display_query = if self.query.is_empty() {
            "Search apps, >commands, =math, cb:clip, :symbols, wp:wallpapers..."
        } else {
            self.query.as_str()
        };
        let query_color = if self.query.is_empty() { fg_muted } else { fg };
        let q_px = 14.0 * scale;
        let text_w = atlas.push_text(
            draw,
            FontFace::DisplaySans,
            display_query,
            dx + pad + 40.0 * scale,
            dy + 14.0 * scale + (input_h - q_px) * 0.5,
            q_px,
            query_color,
        );
        if !self.query.is_empty() {
            // Crisp caret bar
            draw.push_rounded_rect(
                dx + pad + 42.0 * scale + text_w,
                dy + 22.0 * scale,
                2.0 * scale,
                input_h - 16.0 * scale,
                1.0,
                primary,
                0.0,
                [0.0; 4],
                0.0,
            );
        }

        // 2. Mode pills row
        for pill in &self.cached_mode_pills {
            let [x, y, w, h] = pill.rect;
            let active = pill.mode == self.mode;
            draw.push_rounded_rect(
                x,
                y,
                w,
                h,
                h * 0.5,
                if active { primary_ctr } else { surf_low },
                if active { 1.0 } else { 0.0 },
                primary,
                0.0,
            );
            let lbl_px = 11.5 * scale;
            let (tw, _) = atlas.measure_text(FontFace::DisplaySans, pill.mode.label(), lbl_px);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                pill.mode.label(),
                x + (w - tw) * 0.5,
                y + (h - lbl_px) * 0.5,
                lbl_px,
                if active { on_primary_ctr } else { fg_muted },
            );
        }

        // 3. Wallpaper Switcher 3-Layout toggle buttons when in Wallpapers mode
        for btn in &self.cached_wp_layout_btns {
            let [x, y, w, h] = btn.rect;
            let active = btn.layout == config.wallpaper_layout;
            let label = match btn.layout {
                WallpaperSwitcherLayout::BottomStrip => "Strip",
                WallpaperSwitcherLayout::SlantedCarousel3d => "3D Carousel",
                WallpaperSwitcherLayout::HexagonalHoneycomb => "Honeycomb",
            };
            draw.push_rounded_rect(
                x,
                y,
                w,
                h,
                h * 0.5,
                if active { primary_ctr } else { surf_low },
                1.0,
                if active { primary } else { outline },
                0.0,
            );
            let lbl_px = 11.0 * scale;
            let (tw, _) = atlas.measure_text(FontFace::DisplaySans, label, lbl_px);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                label,
                x + (w - tw) * 0.5,
                y + (h - lbl_px) * 0.5,
                lbl_px,
                if active { on_primary_ctr } else { fg_muted },
            );
        }

        // 4. Result rows / Wallpaper cards
        for (idx, row) in self.cached_rows.iter().enumerate() {
            let [x, y, w, h] = row.rect;
            if w <= 1.0 || h <= 1.0 {
                continue;
            }
            let selected = idx == self.selected_index;
            let card_radius = if self.mode == LauncherMode::Wallpapers
                && config.wallpaper_layout == WallpaperSwitcherLayout::HexagonalHoneycomb
            {
                24.0 * scale
            } else {
                14.0 * scale
            };
            draw.push_rounded_rect(
                x,
                y,
                w,
                h,
                card_radius,
                if selected { primary_ctr } else { surf_hi },
                if selected { 1.5 } else { 1.0 },
                if selected { primary } else { outline },
                if selected { shadow * 0.6 } else { 0.0 },
            );

            if self.mode == LauncherMode::Wallpapers {
                // Wallpaper preview swatch bands + title & OKLCH seed dots
                if let Some(swatches) = row.swatches {
                    let preview_h = (h * 0.54).max(28.0 * scale);
                    let inset = 8.0 * scale;
                    let sw_w = (w - inset * 2.0) / 3.0;
                    for (si, col) in swatches.iter().enumerate() {
                        draw.push_rounded_rect(
                            x + inset + si as f32 * sw_w,
                            y + inset,
                            (sw_w - 2.0).max(4.0),
                            preview_h,
                            8.0 * scale,
                            with_alpha(*col, alpha),
                            0.0,
                            [0.0; 4],
                            0.0,
                        );
                    }
                    // 3 OKLCH seed dots
                    for (si, col) in swatches.iter().enumerate() {
                        draw.push_rounded_rect(
                            x + inset + si as f32 * 14.0 * scale,
                            y + h - 16.0 * scale,
                            9.0 * scale,
                            9.0 * scale,
                            4.5 * scale,
                            with_alpha(*col, alpha),
                            0.0,
                            [0.0; 4],
                            0.0,
                        );
                    }
                }
                let title_short: String = row.title.chars().take(18).collect();
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &title_short,
                    x + 10.0 * scale,
                    y + h - 38.0 * scale,
                    12.0 * scale,
                    if selected { on_primary_ctr } else { fg },
                );
            } else {
                let icon_sz = 18.0 * scale;
                let native_uv = sprites.and_then(|sp| match &row.action {
                    LauncherAction::ActivateWindow(hwnd) => sp.uv_for(&format!("hwnd:{hwnd}")),
                    LauncherAction::LaunchAppTarget(target) => sp
                        .uv_for(&format!("path:{}", target.to_ascii_lowercase()))
                        .or_else(|| sp.uv_for(&format!("app:{}", row.title.to_ascii_lowercase()))),
                    _ => None,
                });
                if let Some(uv) = native_uv {
                    draw.push_sprite_quad(
                        x + 12.0 * scale,
                        y + (h - icon_sz) * 0.5,
                        icon_sz,
                        icon_sz,
                        uv,
                        [1.0, 1.0, 1.0, alpha],
                    );
                } else {
                    atlas.push_icon(
                        draw,
                        row.icon,
                        x + 12.0 * scale,
                        y + (h - icon_sz) * 0.5,
                        icon_sz,
                        if selected { on_primary_ctr } else { primary },
                    );
                }
                let title_short: String = row.title.chars().take(48).collect();
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &title_short,
                    x + 40.0 * scale,
                    y + 7.0 * scale,
                    13.0 * scale,
                    if selected { on_primary_ctr } else { fg },
                );
                let sub_short: String = row.subtitle.chars().take(58).collect();
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &sub_short,
                    x + 40.0 * scale,
                    y + 25.0 * scale,
                    10.5 * scale,
                    fg_muted,
                );
                let b_px = 10.5 * scale;
                let (bw, _) = atlas.measure_text(FontFace::MonoTabular, &row.badge, b_px);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &row.badge,
                    x + w - 14.0 * scale - bw,
                    y + (h - b_px) * 0.5,
                    b_px,
                    if selected { on_primary_ctr } else { fg_muted },
                );
            }
        }
    }
}

fn with_alpha(mut rgba: [f32; 4], alpha: f32) -> [f32; 4] {
    rgba[3] *= alpha.clamp(0.0, 1.0);
    rgba
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_gpu::PowerGovernor;

    fn sample_apps() -> Vec<LauncherAppItem> {
        vec![
            LauncherAppItem {
                id: "wt".into(),
                name: "Windows Terminal".into(),
                category: "Developer".into(),
                target: "wt.exe".into(),
                pinned: true,
            },
            LauncherAppItem {
                id: "explorer".into(),
                name: "File Explorer".into(),
                category: "System".into(),
                target: "explorer.exe".into(),
                pinned: false,
            },
        ]
    }

    #[test]
    fn launcher_handles_math_prefixes_and_all_three_wallpaper_layouts() {
        let palette = builtin_preset("halcyon-quartz", true);
        let budget = PowerGovernor::new(Default::default(), 120).evaluate();
        let mut atlas = GlyphAtlas::new();
        let apps = sample_apps();
        let data = LauncherDataContext {
            apps: &apps,
            clipboard: &[],
            wallpapers: &[],
            windows: &[],
        };
        let t0 = Instant::now();

        // 1. Test `= 2 + 2 * 10` inline math evaluation
        let mut launcher = LauncherState::new();
        launcher.open_mode(LauncherMode::Unified, t0);
        for c in "= 2 + 2 * 10".chars() {
            launcher.push_char(c);
        }
        assert_eq!(launcher.mode, LauncherMode::Calculator);
        let cfg = LauncherConfig::default();
        for _ in 0..25 {
            launcher.tick_and_layout(0.02, 1920.0, 1080.0, 1.0, &cfg, 8.0, 8.0, &data);
        }
        let act = launcher.handle_key_down(0x0D, false, None).unwrap();
        assert_eq!(act, LauncherAction::CopyToClipboard("22".into()));

        // 2. Test all 3 Wallpaper Switcher layouts render cleanly
        for layout in [
            WallpaperSwitcherLayout::BottomStrip,
            WallpaperSwitcherLayout::SlantedCarousel3d,
            WallpaperSwitcherLayout::HexagonalHoneycomb,
        ] {
            let wp_cfg = LauncherConfig {
                wallpaper_layout: layout,
                ..LauncherConfig::default()
            };
            launcher.open_mode(LauncherMode::Wallpapers, t0 + Duration::from_secs(1));
            for _ in 0..25 {
                launcher.tick_and_layout(0.02, 1920.0, 1080.0, 1.0, &wp_cfg, 8.0, 8.0, &data);
            }
            let mut draw = UiDrawList::with_capacity(64);
            launcher.emit_draw_primitives(&mut draw, &mut atlas, &palette, &budget, &wp_cfg, 1.0);
            assert!(
                draw.len() > 20,
                "Wallpaper layout {layout:?} rendered too few primitives"
            );
        }
    }
}
