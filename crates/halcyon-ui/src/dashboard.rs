//! 7-Tab Top Dashboard (`Monitor` archetype) extruding smoothly from the top screen bezel into
//! `liquid_frame.wgsl`: `Dash`, `Media` (+ live WASAPI Cava visualizer), `Performance` (live
//! sparklines), `Weather`, `Notes`, `Wallhaven`, and interactive `Terminal` (`ConPTY`).

use std::collections::VecDeque;

use chrono::{Datelike, Local, NaiveDate};
use serde::{Deserialize, Serialize};

use halcyon_audio::SpectrumFrame;
use halcyon_config::DashboardConfig;
use halcyon_gpu::{EffectiveRenderMode, PowerSource, RenderBudget, ShadowQuality};
use halcyon_services::{
    active_lyric_at, MediaSessionSnapshot, NoteDocument, SyncedLyricLine, TelemetrySnapshot,
    WallhavenCategoryFilter, WallhavenWallpaperEntry, WeatherForecastSnapshot,
};
use halcyon_theme::{HalcyonPalette, Rgba8};

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;

/// All 7 tabs of Halcyon's Top Dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DashboardTab {
    Dash,
    Media,
    Performance,
    Weather,
    Notes,
    Wallhaven,
    Terminal,
}

impl DashboardTab {
    /// Display title rendered inside the animated tab header.
    #[must_use]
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

    /// Crisp geometric icon for this tab.
    #[must_use]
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

    /// Parses a tab name from `DashboardConfig.default_tab`.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "media" => Self::Media,
            "performance" | "perf" => Self::Performance,
            "weather" => Self::Weather,
            "notes" => Self::Notes,
            "wallhaven" => Self::Wallhaven,
            "terminal" => Self::Terminal,
            _ => Self::Dash,
        }
    }
}

/// Rolling 120-sample telemetry ring buffer powering the `Performance` tab live sparklines.
#[derive(Debug, Clone)]
pub struct TelemetryHistory {
    capacity: usize,
    pub cpu: VecDeque<f32>,
    pub ram: VecDeque<f32>,
    pub disk: VecDeque<f32>,
    pub net_rx_norm: VecDeque<f32>,
    pub net_tx_norm: VecDeque<f32>,
    peak_net_bps: f32,
}

impl Default for TelemetryHistory {
    fn default() -> Self {
        Self::new(96)
    }
}

impl TelemetryHistory {
    /// Creates a new telemetry history buffer holding up to `capacity` samples.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.clamp(16, 240);
        Self {
            capacity: cap,
            cpu: VecDeque::with_capacity(cap),
            ram: VecDeque::with_capacity(cap),
            disk: VecDeque::with_capacity(cap),
            net_rx_norm: VecDeque::with_capacity(cap),
            net_tx_norm: VecDeque::with_capacity(cap),
            peak_net_bps: 1_048_576.0, // 1 MiB/s initial scale
        }
    }

    /// Pushes a fresh `TelemetrySnapshot` into all rolling series.
    pub fn push(&mut self, snap: &TelemetrySnapshot) {
        let cpu = (snap.cpu_percent / 100.0).clamp(0.0, 1.0);
        let ram = if snap.ram_total_bytes > 0 {
            (snap.ram_used_bytes as f64 / snap.ram_total_bytes as f64) as f32
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let disk = (snap.disk_used_percent / 100.0).clamp(0.0, 1.0);

        let rx = snap.net_rx_bytes_per_sec as f32;
        let tx = snap.net_tx_bytes_per_sec as f32;
        self.peak_net_bps = (self.peak_net_bps * 0.96).max(rx).max(tx).max(65_536.0);
        let rx_n = (rx / self.peak_net_bps).clamp(0.0, 1.0);
        let tx_n = (tx / self.peak_net_bps).clamp(0.0, 1.0);

        push_ring(&mut self.cpu, cpu, self.capacity);
        push_ring(&mut self.ram, ram, self.capacity);
        push_ring(&mut self.disk, disk, self.capacity);
        push_ring(&mut self.net_rx_norm, rx_n, self.capacity);
        push_ring(&mut self.net_tx_norm, tx_n, self.capacity);
    }
}

fn push_ring(ring: &mut VecDeque<f32>, val: f32, cap: usize) {
    if ring.len() >= cap {
        ring.pop_front();
    }
    ring.push_back(val);
}

/// Platform-neutral styled terminal line rendered inside the Dashboard `Terminal` tab.
#[derive(Debug, Clone, Default)]
pub struct DashboardTerminalRow {
    pub spans: Vec<(String, Option<u8>)>,
}

/// Live data context supplied by `halcyon-shell` when assembling a Dashboard frame.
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

/// Interactive action emitted by the Top Dashboard back to `halcyon-shell`.
#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone)]
struct ClickRegion {
    rect: [f32; 4],
    action: DashboardAction,
}

#[derive(Debug, Clone)]
struct TabHit {
    tab: DashboardTab,
    rect: [f32; 4],
}

/// Stateful spring-animated 7-Tab Top Dashboard drawer.
#[derive(Debug, Clone)]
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

impl Default for DashboardState {
    fn default() -> Self {
        Self::new()
    }
}

impl DashboardState {
    /// Creates a closed Top Dashboard initialized to the current local calendar month.
    #[must_use]
    pub fn new() -> Self {
        let today = Local::now().date_naive();
        Self {
            open: false,
            active_tab: DashboardTab::Dash,
            calendar_year: today.year(),
            calendar_month: today.month(),
            wallhaven_query: String::new(),
            wallhaven_category: WallhavenCategoryFilter::All,
            terminal_input_line: String::new(),
            open_spring: Spring1D::new(0.0, 320.0, 28.0),
            tab_indicator_x: Spring1D::new(0.0, 380.0, 32.0),
            tab_indicator_w: Spring1D::new(64.0, 380.0, 32.0),
            drawer_rect: [0.0; 4],
            tab_hits: Vec::new(),
            click_regions: Vec::new(),
            cal_prev_rect: [0.0; 4],
            cal_next_rect: [0.0; 4],
            wh_chip_rects: Vec::new(),
        }
    }

    /// Returns `true` when the Dashboard is open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Returns `true` when the Dashboard should still render (including closing spring).
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.open || self.open_spring.value > 0.015
    }

    /// Returns `true` when the currently active Dashboard tab accepts live keyboard text input.
    #[must_use]
    pub const fn wants_keyboard(&self) -> bool {
        self.open
            && matches!(
                self.active_tab,
                DashboardTab::Notes | DashboardTab::Wallhaven | DashboardTab::Terminal
            )
    }

    /// Returns `true` when the live WASAPI audio spectrum visualizer is visible on screen.
    #[must_use]
    pub fn shows_live_visualizer(&self) -> bool {
        self.is_rendered() && self.active_tab == DashboardTab::Media
    }

    /// Toggles the Top Dashboard open/closed.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.open_spring
            .set_target(if self.open { 1.0 } else { 0.0 });
    }

    /// Opens the Top Dashboard directly to `tab`.
    pub fn open_tab(&mut self, tab: DashboardTab) {
        self.open = true;
        self.active_tab = tab;
        self.open_spring.set_target(1.0);
    }

    /// Closes the Top Dashboard with spring retraction.
    pub fn close(&mut self) {
        self.open = false;
        self.open_spring.set_target(0.0);
    }

    /// Returns the enabled ordered list of tabs respecting `DashboardConfig`.
    #[must_use]
    pub fn visible_tabs(config: &DashboardConfig) -> Vec<DashboardTab> {
        let mut tabs = vec![
            DashboardTab::Dash,
            DashboardTab::Media,
            DashboardTab::Performance,
            DashboardTab::Weather,
            DashboardTab::Notes,
        ];
        if config.enable_wallhaven_tab {
            tabs.push(DashboardTab::Wallhaven);
        }
        if config.enable_conpty_terminal {
            tabs.push(DashboardTab::Terminal);
        }
        tabs
    }

    /// Steps open & tab-indicator springs and updates drawer geometry.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_secs: f32,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        config: &DashboardConfig,
        frame_border_px: f32,
        top_edge_inset: f32,
    ) -> bool {
        let open_anim = self.open_spring.step(dt_secs);
        let scale = dpi_scale.clamp(1.0, 4.0);
        let reveal = self.open_spring.value.clamp(0.0, 1.0);

        let w = (860.0 * scale).min(screen_w - 48.0 * scale).max(460.0);
        let full_h = (500.0 * scale).min(screen_h - 96.0 * scale).max(320.0);
        let x = (screen_w - w) * 0.5;
        let anchor_top = (frame_border_px * scale).max(top_edge_inset);
        let y = anchor_top - (1.0 - reveal) * (full_h + 10.0 * scale);
        self.drawer_rect = [x, y, w, full_h];

        // Compute tab hit rects and update animated tab indicator spring targets.
        self.tab_hits.clear();
        let tabs = Self::visible_tabs(config);
        let pad = 16.0 * scale;
        let tab_bar_w = (w - pad * 2.0).max(120.0);
        let slot_w = tab_bar_w / tabs.len().max(1) as f32;
        let tab_y = y + 10.0 * scale;
        let tab_h = 34.0 * scale;

        for (idx, tab) in tabs.iter().copied().enumerate() {
            let tx = x + pad + idx as f32 * slot_w;
            self.tab_hits.push(TabHit {
                tab,
                rect: [tx, tab_y, slot_w, tab_h],
            });
            if tab == self.active_tab {
                let ind_w = (slot_w * 0.62).max(40.0 * scale);
                self.tab_indicator_x.set_target(tx + (slot_w - ind_w) * 0.5);
                self.tab_indicator_w.set_target(ind_w);
            }
        }

        let ix_anim = self.tab_indicator_x.step(dt_secs);
        let iw_anim = self.tab_indicator_w.step(dt_secs);
        open_anim || ix_anim || iw_anim
    }

    /// Handles printable text characters typed while Notes, Wallhaven, or Terminal is active.
    pub fn handle_text_char(&mut self, ch: char) -> Option<DashboardAction> {
        if !self.open {
            return None;
        }
        match self.active_tab {
            DashboardTab::Notes => Some(DashboardAction::NoteTypeChar(ch)),
            DashboardTab::Wallhaven => {
                self.wallhaven_query.push(ch);
                None
            }
            DashboardTab::Terminal => {
                self.terminal_input_line.push(ch);
                None
            }
            _ => None,
        }
    }

    /// Handles navigation and command keys (`Escape`, `Enter`, `Backspace`, `Ctrl+C`).
    pub fn handle_key_down(&mut self, vk: u16, ctrl: bool) -> Option<DashboardAction> {
        if !self.open {
            return None;
        }
        if vk == 0x1B {
            self.close();
            return Some(DashboardAction::Close);
        }
        match self.active_tab {
            DashboardTab::Notes => match vk {
                0x08 => Some(DashboardAction::NoteBackspace),
                0x0D => Some(DashboardAction::NoteNewline),
                _ => None,
            },
            DashboardTab::Wallhaven => match vk {
                0x08 => {
                    self.wallhaven_query.pop();
                    None
                }
                0x0D => Some(DashboardAction::WallhavenSearch {
                    query: self.wallhaven_query.clone(),
                    category: self.wallhaven_category,
                }),
                _ => None,
            },
            DashboardTab::Terminal => match vk {
                0x43 if ctrl => {
                    self.terminal_input_line.clear();
                    Some(DashboardAction::TerminalSendCtrlC)
                }
                0x08 => {
                    self.terminal_input_line.pop();
                    None
                }
                0x0D => {
                    let mut cmd = std::mem::take(&mut self.terminal_input_line);
                    cmd.push('\r');
                    Some(DashboardAction::TerminalSendInput(cmd))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Scrolls between Dashboard tabs when wheeling over the tab bar header.
    pub fn handle_wheel(
        &mut self,
        px: f32,
        py: f32,
        delta_y: f32,
        config: &DashboardConfig,
    ) -> bool {
        if !self.open {
            return false;
        }
        let [dx, dy, dw, _] = self.drawer_rect;
        if px < dx || px > dx + dw || py < dy || py > dy + 60.0 {
            return false;
        }
        let tabs = Self::visible_tabs(config);
        let cur = tabs.iter().position(|&t| t == self.active_tab).unwrap_or(0);
        let next = if delta_y < 0.0 {
            (cur + 1).min(tabs.len().saturating_sub(1))
        } else {
            cur.saturating_sub(1)
        };
        if let Some(&tab) = tabs.get(next) {
            self.active_tab = tab;
            return true;
        }
        false
    }

    /// Handles left-clicks on tabs, calendar arrows, media controls, notes, wallhaven, and terminal buttons.
    pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<DashboardAction> {
        if !self.open {
            return None;
        }
        if !self.contains_point(px, py) {
            self.close();
            return Some(DashboardAction::Close);
        }

        for hit in &self.tab_hits {
            if rect_contains(hit.rect, px, py) {
                self.active_tab = hit.tab;
                return None;
            }
        }

        if self.active_tab == DashboardTab::Dash {
            if rect_contains(self.cal_prev_rect, px, py) {
                self.step_calendar_month(-1);
                return None;
            }
            if rect_contains(self.cal_next_rect, px, py) {
                self.step_calendar_month(1);
                return None;
            }
        }

        if self.active_tab == DashboardTab::Wallhaven {
            for &(cat, rect) in &self.wh_chip_rects {
                if rect_contains(rect, px, py) {
                    self.wallhaven_category = cat;
                    return Some(DashboardAction::WallhavenSearch {
                        query: self.wallhaven_query.clone(),
                        category: cat,
                    });
                }
            }
        }

        for region in &self.click_regions {
            if rect_contains(region.rect, px, py) {
                return Some(region.action.clone());
            }
        }

        None
    }

    fn step_calendar_month(&mut self, delta: i32) {
        let total = self.calendar_year * 12 + (self.calendar_month as i32 - 1) + delta;
        self.calendar_year = total.div_euclid(12);
        self.calendar_month = (total.rem_euclid(12) + 1) as u32;
    }

    /// Returns `true` when `(px, py)` lies inside the Dashboard drawer rectangle.
    #[must_use]
    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        self.is_rendered() && rect_contains(self.drawer_rect, px, py)
    }

    /// Registers the extruding Top Dashboard rect in `liquid_frame.wgsl` + `WM_NCHITTEST`.
    pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>) {
        if !self.is_rendered() {
            return;
        }
        let scale = dpi_scale.clamp(1.0, 4.0);
        let [x, y, w, h] = self.drawer_rect;
        let r = 22.0 * scale;
        out.push(HitRect {
            center_x: x + w * 0.5,
            center_y: y + h * 0.5,
            half_w: w * 0.5,
            half_h: h * 0.5,
            // Extruding downward from top screen bezel: flush top fillets, rounded bottom corners.
            radii: [0.0, r, r, 0.0],
        });
    }

    /// Emits all instanced primitives for the animated Tab Bar and active Dashboard tab.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &DashboardConfig,
        data: &DashboardDataContext<'_>,
        dpi_scale: f32,
    ) {
        self.click_regions.clear();
        self.wh_chip_rects.clear();
        self.cal_prev_rect = [0.0; 4];
        self.cal_next_rect = [0.0; 4];

        if !self.is_rendered() {
            return;
        }

        let scale = dpi_scale.clamp(1.0, 4.0);
        let alpha = self.open_spring.value.clamp(0.0, 1.0);
        let [dx, dy, dw, dh] = self.drawer_rect;
        let pad = 16.0 * scale;

        let fg = with_alpha(palette.on_surface.to_f32_array(), alpha);
        let fg_muted = with_alpha(palette.on_surface_variant.to_f32_array(), alpha);
        let primary = with_alpha(palette.primary.to_f32_array(), alpha);
        let secondary = with_alpha(palette.secondary.to_f32_array(), alpha);
        let tertiary = with_alpha(palette.tertiary.to_f32_array(), alpha);
        let surf_low = with_alpha(palette.surface_container_low.to_f32_array(), 0.90 * alpha);
        let surf_hi = with_alpha(palette.surface_container_high.to_f32_array(), 0.94 * alpha);
        let outline = with_alpha(palette.outline_variant.to_f32_array(), 0.85 * alpha);
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 8.0 * scale,
        };

        // 1. Animated Tab Header (exact Caelestia Tabs.qml: icon + label + sliding 3px primary pill + 1px divider)
        for hit in &self.tab_hits {
            let [tx, ty, tw, th] = hit.rect;
            let active = hit.tab == self.active_tab;
            let icon_sz = 14.0 * scale;
            let lbl_px = 12.0 * scale;
            let (lw, _) = atlas.measure_text(FontFace::DisplaySans, hit.tab.label(), lbl_px);
            let group_w = icon_sz + 6.0 * scale + lw;
            let gx = tx + (tw - group_w) * 0.5;
            atlas.push_icon(
                draw,
                hit.tab.icon(),
                gx,
                ty + (th - icon_sz) * 0.5,
                icon_sz,
                if active { primary } else { fg_muted },
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                hit.tab.label(),
                gx + icon_sz + 6.0 * scale,
                ty + (th - lbl_px) * 0.5,
                lbl_px,
                if active { fg } else { fg_muted },
            );
        }

        let sep_y = dy + 50.0 * scale;
        draw.push_rounded_rect(
            self.tab_indicator_x.value,
            sep_y - 3.0 * scale,
            self.tab_indicator_w.value,
            3.0 * scale,
            1.5 * scale,
            primary,
            0.0,
            [0.0; 4],
            0.0,
        );
        draw.push_rounded_rect(
            dx + pad,
            sep_y,
            dw - pad * 2.0,
            1.0,
            0.0,
            outline,
            0.0,
            [0.0; 4],
            0.0,
        );

        let body_x = dx + pad;
        let body_y = sep_y + 12.0 * scale;
        let body_w = (dw - pad * 2.0).max(200.0);
        let body_h = (dh - (body_y - dy) - pad).max(160.0);

        match self.active_tab {
            DashboardTab::Dash => {
                self.emit_dash_tab(
                    draw,
                    atlas,
                    palette,
                    config,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                    secondary,
                    tertiary,
                    shadow,
                );
            }
            DashboardTab::Media => {
                self.emit_media_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                    tertiary,
                    shadow,
                );
            }
            DashboardTab::Performance => {
                self.emit_performance_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                    secondary,
                    tertiary,
                    shadow,
                );
            }
            DashboardTab::Weather => {
                self.emit_weather_tab(
                    draw,
                    atlas,
                    config,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                    secondary,
                    shadow,
                );
            }
            DashboardTab::Notes => {
                self.emit_notes_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                    shadow,
                );
            }
            DashboardTab::Wallhaven => {
                self.emit_wallhaven_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                    shadow,
                );
            }
            DashboardTab::Terminal => {
                self.emit_terminal_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [body_x, body_y, body_w, body_h],
                    scale,
                    alpha,
                    surf_low,
                    surf_hi,
                    outline,
                    fg,
                    fg_muted,
                    primary,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_dash_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        config: &DashboardConfig,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
        secondary: [f32; 4],
        tertiary: [f32; 4],
        shadow: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let gap = 12.0 * scale;
        let left_w = aw * 0.44;
        let right_w = aw - left_w - gap;

        // Left Top: User + Clock Hero Card
        let hero_h = 124.0 * scale;
        draw.push_rounded_rect(
            ax,
            ay,
            left_w,
            hero_h,
            16.0 * scale,
            surf_hi,
            1.0,
            outline,
            shadow,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            data.clock_primary,
            ax + 18.0 * scale,
            ay + 16.0 * scale,
            34.0 * scale,
            fg,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            data.clock_date,
            ax + 18.0 * scale,
            ay + 58.0 * scale,
            13.0 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &format!("{}  |  {:?}", data.user_name, data.gpu_mode),
            ax + 18.0 * scale,
            ay + 88.0 * scale,
            12.0 * scale,
            primary,
        );

        // Left Mid: Weather + Quick Media
        let mid_y = ay + hero_h + gap;
        let mid_h = 112.0 * scale;
        draw.push_rounded_rect(
            ax,
            mid_y,
            left_w,
            mid_h,
            16.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        let temp_str =
            WeatherForecastSnapshot::format_temp(data.weather.temp_c, config.use_celsius);
        atlas.push_icon(
            draw,
            VectorIcon::WeatherSun,
            ax + 16.0 * scale,
            mid_y + 16.0 * scale,
            22.0 * scale,
            tertiary,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &temp_str,
            ax + 46.0 * scale,
            mid_y + 14.0 * scale,
            22.0 * scale,
            fg,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &format!("{} - {}", data.weather.city, data.weather.condition_label),
            ax + 16.0 * scale,
            mid_y + 46.0 * scale,
            12.0 * scale,
            fg_muted,
        );
        let track_line = data
            .media
            .map(|m| format!("{} - {}", m.title, m.artist))
            .unwrap_or_else(|| "No active media session".to_string());
        let short_track: String = track_line.chars().take(34).collect();
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &short_track,
            ax + 16.0 * scale,
            mid_y + 76.0 * scale,
            11.5 * scale,
            fg,
        );

        // Left Bottom: 4 Resource Ring Gauges (CPU, RAM, Disk, Battery)
        let res_y = mid_y + mid_h + gap;
        let res_h = (ah - (res_y - ay)).max(84.0 * scale);
        draw.push_rounded_rect(
            ax,
            res_y,
            left_w,
            res_h,
            16.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        let ram_pct = if data.telemetry.ram_total_bytes > 0 {
            (data.telemetry.ram_used_bytes as f64 / data.telemetry.ram_total_bytes as f64) as f32
        } else {
            0.0
        };
        let batt_pct = match data.power_source {
            PowerSource::Ac => 1.0,
            PowerSource::DcBattery { percent, .. } => f32::from(percent) / 100.0,
        };
        let rings = [
            ("CPU", data.telemetry.cpu_percent / 100.0, primary),
            ("RAM", ram_pct, secondary),
            ("DSK", data.telemetry.disk_used_percent / 100.0, tertiary),
            (
                "PWR",
                batt_pct,
                with_alpha(palette.success.to_f32_array(), alpha),
            ),
        ];
        let track = with_alpha(
            palette.surface_container_highest.to_f32_array(),
            0.8 * alpha,
        );
        let cell_w = left_w / 4.0;
        let ring_sz = 46.0 * scale;
        for (i, (lbl, val, col)) in rings.into_iter().enumerate() {
            let cx = ax + i as f32 * cell_w + (cell_w - ring_sz) * 0.5;
            let cy = res_y + 12.0 * scale;
            draw.push_ring_gauge(cx, cy, ring_sz, 4.5 * scale, val, col, track);
            let pct_s = format!("{}%", (val.clamp(0.0, 1.0) * 100.0).round() as i32);
            let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &pct_s, 10.5 * scale);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &pct_s,
                cx + (ring_sz - tw) * 0.5,
                cy + (ring_sz - 10.5 * scale) * 0.5,
                10.5 * scale,
                fg,
            );
            let (lw, _) = atlas.measure_text(FontFace::DisplaySans, lbl, 10.0 * scale);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                lbl,
                cx + (ring_sz - lw) * 0.5,
                cy + ring_sz + 5.0 * scale,
                10.0 * scale,
                fg_muted,
            );
        }

        // Right Panel: Interactive Monthly Calendar Grid
        let rx = ax + left_w + gap;
        draw.push_rounded_rect(
            rx,
            ay,
            right_w,
            ah,
            16.0 * scale,
            surf_hi,
            1.0,
            outline,
            shadow,
        );
        let month_name = month_title(self.calendar_year, self.calendar_month);
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &month_name,
            rx + 20.0 * scale,
            ay + 18.0 * scale,
            16.0 * scale,
            fg,
        );

        let btn_sz = 26.0 * scale;
        self.cal_prev_rect = [
            rx + right_w - 74.0 * scale,
            ay + 14.0 * scale,
            btn_sz,
            btn_sz,
        ];
        self.cal_next_rect = [
            rx + right_w - 42.0 * scale,
            ay + 14.0 * scale,
            btn_sz,
            btn_sz,
        ];
        draw.push_rounded_rect(
            self.cal_prev_rect[0],
            self.cal_prev_rect[1],
            btn_sz,
            btn_sz,
            8.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        draw.push_rounded_rect(
            self.cal_next_rect[0],
            self.cal_next_rect[1],
            btn_sz,
            btn_sz,
            8.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            "<",
            self.cal_prev_rect[0] + 8.0 * scale,
            self.cal_prev_rect[1] + 6.0 * scale,
            13.0 * scale,
            fg,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            ">",
            self.cal_next_rect[0] + 8.0 * scale,
            self.cal_next_rect[1] + 6.0 * scale,
            13.0 * scale,
            fg,
        );

        let weekdays = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
        let grid_x = rx + 18.0 * scale;
        let grid_w = right_w - 36.0 * scale;
        let col_w = grid_w / 7.0;
        let hdr_y = ay + 54.0 * scale;
        for (i, wd) in weekdays.iter().enumerate() {
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                wd,
                grid_x + i as f32 * col_w + 10.0 * scale,
                hdr_y,
                11.0 * scale,
                fg_muted,
            );
        }

        let today = Local::now().date_naive();
        if let Some(first) = NaiveDate::from_ymd_opt(self.calendar_year, self.calendar_month, 1) {
            let lead = first.weekday().num_days_from_monday() as usize;
            let days_in_month = days_in_calendar_month(self.calendar_year, self.calendar_month);
            let row_h = ((ah - 92.0 * scale) / 6.0).min(48.0 * scale);
            for day in 1..=days_in_month {
                let slot = lead + (day as usize - 1);
                let r = slot / 7;
                let c = slot % 7;
                let cx = grid_x + c as f32 * col_w;
                let cy = ay + 80.0 * scale + r as f32 * row_h;
                let is_today = self.calendar_year == today.year()
                    && self.calendar_month == today.month()
                    && day == today.day();
                if is_today {
                    draw.push_rounded_rect(
                        cx + 4.0 * scale,
                        cy,
                        col_w - 8.0 * scale,
                        row_h - 6.0 * scale,
                        10.0 * scale,
                        primary,
                        0.0,
                        [0.0; 4],
                        0.0,
                    );
                }
                let ds = format!("{day:2}");
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &ds,
                    cx + 10.0 * scale,
                    cy + (row_h - 18.0 * scale) * 0.5,
                    12.5 * scale,
                    if is_today {
                        with_alpha(palette.on_primary.to_f32_array(), alpha)
                    } else {
                        fg
                    },
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_media_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
        tertiary: [f32; 4],
        shadow: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let top_h = 164.0 * scale;
        draw.push_rounded_rect(
            ax,
            ay,
            aw,
            top_h,
            16.0 * scale,
            surf_hi,
            1.0,
            outline,
            shadow,
        );

        // Cover chroma emblem + beat pulse ring
        let art_sz = 124.0 * scale;
        let beat_boost = data.spectrum.beat_intensity * 4.0 * scale;
        draw.push_rounded_rect(
            ax + 20.0 * scale - beat_boost * 0.5,
            ay + 20.0 * scale - beat_boost * 0.5,
            art_sz + beat_boost,
            art_sz + beat_boost,
            18.0 * scale,
            with_alpha(palette.primary_container.to_f32_array(), 0.9 * alpha),
            1.5,
            primary,
            shadow,
        );
        atlas.push_icon(
            draw,
            VectorIcon::Sparkles,
            ax + 20.0 * scale + (art_sz - 36.0 * scale) * 0.5,
            ay + 20.0 * scale + (art_sz - 36.0 * scale) * 0.5,
            36.0 * scale,
            primary,
        );

        let info_x = ax + art_sz + 40.0 * scale;
        let info_w = (aw - art_sz - 60.0 * scale).max(120.0);
        let (title, artist, playing, pos, dur) = match data.media {
            Some(m) => (
                m.title.as_str(),
                m.artist.as_str(),
                m.is_playing,
                m.position_secs,
                m.duration_secs,
            ),
            None => (
                "Nothing Playing",
                "Play audio in Spotify, Browser, or VLC for live GSMTC + WASAPI FFT",
                false,
                0.0,
                0.0,
            ),
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &title.chars().take(42).collect::<String>(),
            info_x,
            ay + 22.0 * scale,
            18.0 * scale,
            fg,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &artist.chars().take(54).collect::<String>(),
            info_x,
            ay + 48.0 * scale,
            13.0 * scale,
            fg_muted,
        );

        // Timeline bar + tabular MM:SS readout
        let progress = if dur > 0.1 { (pos / dur) as f32 } else { 0.0 };
        let track = with_alpha(
            palette.surface_container_highest.to_f32_array(),
            0.85 * alpha,
        );
        draw.push_progress_bar(
            info_x,
            ay + 82.0 * scale,
            info_w,
            6.0 * scale,
            progress,
            false,
            track,
            primary,
        );
        let time_label = format!("{} / {}", format_mmss(pos), format_mmss(dur));
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &time_label,
            info_x,
            ay + 94.0 * scale,
            11.0 * scale,
            fg_muted,
        );

        // Transport buttons (Prev / Play-Pause / Next)
        let btn_y = ay + 114.0 * scale;
        let btn_sz = 34.0 * scale;
        let buttons = [
            (VectorIcon::MediaPrev, DashboardAction::MediaPrevious),
            (
                if playing {
                    VectorIcon::MediaPause
                } else {
                    VectorIcon::MediaPlay
                },
                DashboardAction::MediaPlayPause,
            ),
            (VectorIcon::MediaNext, DashboardAction::MediaNext),
        ];
        for (i, (icon, act)) in buttons.into_iter().enumerate() {
            let bx = info_x + i as f32 * (btn_sz + 12.0 * scale);
            let rect = [bx, btn_y, btn_sz, btn_sz];
            let is_center = i == 1;
            draw.push_rounded_rect(
                bx,
                btn_y,
                btn_sz,
                btn_sz,
                btn_sz * 0.5,
                if is_center { primary } else { surf_low },
                1.0,
                if is_center { primary } else { outline },
                0.0,
            );
            atlas.push_icon(
                draw,
                icon,
                bx + (btn_sz - 16.0 * scale) * 0.5,
                btn_y + (btn_sz - 16.0 * scale) * 0.5,
                16.0 * scale,
                if is_center {
                    with_alpha(palette.on_primary.to_f32_array(), alpha)
                } else {
                    fg
                },
            );
            self.click_regions.push(ClickRegion { rect, action: act });
        }

        // Bottom Panel: Live WASAPI `rustfft` Cava Spectrum Visualizer + Synced Lyric Line
        let vis_y = ay + top_h + 12.0 * scale;
        let vis_h = (ah - top_h - 12.0 * scale).max(120.0 * scale);
        draw.push_rounded_rect(
            ax,
            vis_y,
            aw,
            vis_h,
            16.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            if data.spectrum.is_audible {
                "WASAPI LOOPBACK FFT  [LIVE]"
            } else {
                "WASAPI LOOPBACK FFT  [IDLE 0-FPS]"
            },
            ax + 16.0 * scale,
            vis_y + 12.0 * scale,
            11.0 * scale,
            fg_muted,
        );
        let vis_rect = [
            ax + 18.0 * scale,
            vis_y + 34.0 * scale,
            aw - 36.0 * scale,
            vis_h - 72.0 * scale,
        ];
        draw.push_sparkline(vis_rect, &data.spectrum.bars, primary, tertiary);

        let lyric_text = active_lyric_at(data.lyrics, (pos * 1000.0) as u64)
            .map(|l| l.text.as_str())
            .unwrap_or("Synced LRC lyrics ready");
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &lyric_text.chars().take(72).collect::<String>(),
            ax + 18.0 * scale,
            vis_y + vis_h - 28.0 * scale,
            12.5 * scale,
            fg,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_performance_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
        secondary: [f32; 4],
        tertiary: [f32; 4],
        shadow: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let gap = 12.0 * scale;
        let col_w = (aw - gap) * 0.5;
        let card_h = (ah - gap * 2.0) / 3.0;

        let cpu_s: Vec<f32> = data.history.cpu.iter().copied().collect();
        let ram_s: Vec<f32> = data.history.ram.iter().copied().collect();
        let rx_s: Vec<f32> = data.history.net_rx_norm.iter().copied().collect();
        let tx_s: Vec<f32> = data.history.net_tx_norm.iter().copied().collect();

        let used_gib = data.telemetry.ram_used_bytes as f64 / 1_073_741_824.0;
        let total_gib = data.telemetry.ram_total_bytes as f64 / 1_073_741_824.0;

        // Card 1: CPU Sparkline
        draw.push_rounded_rect(
            ax,
            ay,
            col_w,
            card_h,
            14.0 * scale,
            surf_hi,
            1.0,
            outline,
            shadow,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "CPU Utilization",
            ax + 14.0 * scale,
            ay + 10.0 * scale,
            12.5 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &format!("{:5.1}%", data.telemetry.cpu_percent),
            ax + col_w - 78.0 * scale,
            ay + 10.0 * scale,
            14.0 * scale,
            fg,
        );
        draw.push_sparkline(
            [
                ax + 14.0 * scale,
                ay + 34.0 * scale,
                col_w - 28.0 * scale,
                card_h - 46.0 * scale,
            ],
            &cpu_s,
            with_alpha(primary, 0.72),
            primary,
        );

        // Card 2: Memory Sparkline
        let c2_x = ax + col_w + gap;
        draw.push_rounded_rect(
            c2_x,
            ay,
            col_w,
            card_h,
            14.0 * scale,
            surf_hi,
            1.0,
            outline,
            shadow,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Memory",
            c2_x + 14.0 * scale,
            ay + 10.0 * scale,
            12.5 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &format!("{used_gib:.1} / {total_gib:.1} GiB"),
            c2_x + col_w - 144.0 * scale,
            ay + 10.0 * scale,
            13.0 * scale,
            fg,
        );
        draw.push_sparkline(
            [
                c2_x + 14.0 * scale,
                ay + 34.0 * scale,
                col_w - 28.0 * scale,
                card_h - 46.0 * scale,
            ],
            &ram_s,
            with_alpha(secondary, 0.72),
            secondary,
        );

        // Card 3: Network Downlink Sparkline
        let r2_y = ay + card_h + gap;
        draw.push_rounded_rect(
            ax,
            r2_y,
            col_w,
            card_h,
            14.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Network Downlink",
            ax + 14.0 * scale,
            r2_y + 10.0 * scale,
            12.5 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &format_rate(data.telemetry.net_rx_bytes_per_sec),
            ax + col_w - 108.0 * scale,
            r2_y + 10.0 * scale,
            13.0 * scale,
            fg,
        );
        draw.push_sparkline(
            [
                ax + 14.0 * scale,
                r2_y + 34.0 * scale,
                col_w - 28.0 * scale,
                card_h - 46.0 * scale,
            ],
            &rx_s,
            with_alpha(tertiary, 0.75),
            tertiary,
        );

        // Card 4: Network Uplink Sparkline
        draw.push_rounded_rect(
            c2_x,
            r2_y,
            col_w,
            card_h,
            14.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Network Uplink",
            c2_x + 14.0 * scale,
            r2_y + 10.0 * scale,
            12.5 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &format_rate(data.telemetry.net_tx_bytes_per_sec),
            c2_x + col_w - 108.0 * scale,
            r2_y + 10.0 * scale,
            13.0 * scale,
            fg,
        );
        draw.push_sparkline(
            [
                c2_x + 14.0 * scale,
                r2_y + 34.0 * scale,
                col_w - 28.0 * scale,
                card_h - 46.0 * scale,
            ],
            &tx_s,
            with_alpha(palette.success.to_f32_array(), 0.75 * alpha),
            with_alpha(palette.success.to_f32_array(), alpha),
        );

        // Card 5: Storage & GPU Governor Card
        let r3_y = r2_y + card_h + gap;
        let track = with_alpha(
            palette.surface_container_highest.to_f32_array(),
            0.85 * alpha,
        );
        draw.push_rounded_rect(
            ax,
            r3_y,
            col_w,
            card_h,
            14.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "System Drive (C:)",
            ax + 14.0 * scale,
            r3_y + 12.0 * scale,
            12.5 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &format!("{:.1}% used", data.telemetry.disk_used_percent),
            ax + col_w - 92.0 * scale,
            r3_y + 12.0 * scale,
            12.5 * scale,
            fg,
        );
        draw.push_progress_bar(
            ax + 14.0 * scale,
            r3_y + 42.0 * scale,
            col_w - 28.0 * scale,
            10.0 * scale,
            data.telemetry.disk_used_percent / 100.0,
            false,
            track,
            tertiary,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &format!(
                "GPU: {} ({:?})",
                data.gpu_adapter_name.chars().take(28).collect::<String>(),
                data.gpu_mode
            ),
            ax + 14.0 * scale,
            r3_y + 66.0 * scale,
            11.5 * scale,
            primary,
        );

        // Card 6: Battery Tank
        draw.push_rounded_rect(
            c2_x,
            r3_y,
            col_w,
            card_h,
            14.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        let (pwr_title, pwr_val) = match data.power_source {
            PowerSource::Ac => ("AC Mains Power (Full Performance)".to_string(), 1.0_f32),
            PowerSource::DcBattery {
                percent,
                windows_battery_saver,
            } => (
                format!(
                    "DC Battery {}%{}",
                    percent,
                    if windows_battery_saver {
                        " [Saver]"
                    } else {
                        ""
                    }
                ),
                f32::from(percent) / 100.0,
            ),
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Power & Battery Tank",
            c2_x + 14.0 * scale,
            r3_y + 12.0 * scale,
            12.5 * scale,
            fg_muted,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &pwr_title,
            c2_x + 14.0 * scale,
            r3_y + 36.0 * scale,
            12.0 * scale,
            fg,
        );
        draw.push_progress_bar(
            c2_x + 14.0 * scale,
            r3_y + 62.0 * scale,
            col_w - 28.0 * scale,
            14.0 * scale,
            pwr_val,
            false,
            track,
            with_alpha(palette.success.to_f32_array(), alpha),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_weather_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        config: &DashboardConfig,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        _alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
        secondary: [f32; 4],
        shadow: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let top_h = 112.0 * scale;
        draw.push_rounded_rect(
            ax,
            ay,
            aw,
            top_h,
            16.0 * scale,
            surf_hi,
            1.0,
            outline,
            shadow,
        );
        let temp_now =
            WeatherForecastSnapshot::format_temp(data.weather.temp_c, config.use_celsius);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &temp_now,
            ax + 22.0 * scale,
            ay + 18.0 * scale,
            36.0 * scale,
            fg,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &format!("{}  —  {}", data.weather.city, data.weather.condition_label),
            ax + 148.0 * scale,
            ay + 24.0 * scale,
            16.0 * scale,
            fg,
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &format!(
                "Humidity {}%  |  Wind {:.1} km/h  |  {}",
                data.weather.humidity_percent,
                data.weather.wind_kmh,
                if data.weather.is_live {
                    "LIVE"
                } else {
                    "CACHED"
                }
            ),
            ax + 148.0 * scale,
            ay + 54.0 * scale,
            12.0 * scale,
            fg_muted,
        );

        let refresh_rect = [
            ax + aw - 104.0 * scale,
            ay + 24.0 * scale,
            86.0 * scale,
            30.0 * scale,
        ];
        draw.push_rounded_rect(
            refresh_rect[0],
            refresh_rect[1],
            refresh_rect[2],
            refresh_rect[3],
            10.0 * scale,
            surf_low,
            1.0,
            primary,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Refresh",
            refresh_rect[0] + 18.0 * scale,
            refresh_rect[1] + 8.0 * scale,
            12.0 * scale,
            primary,
        );
        self.click_regions.push(ClickRegion {
            rect: refresh_rect,
            action: DashboardAction::RefreshWeather,
        });

        // Hourly strip
        let hr_y = ay + top_h + 12.0 * scale;
        let hr_h = 104.0 * scale;
        draw.push_rounded_rect(
            ax,
            hr_y,
            aw,
            hr_h,
            16.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        let n_hr = data.weather.hourly.len().clamp(1, 8);
        let slot_w = (aw - 24.0 * scale) / n_hr as f32;
        for (i, slot) in data.weather.hourly.iter().take(8).enumerate() {
            let sx = ax + 12.0 * scale + i as f32 * slot_w;
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &slot.hour_label,
                sx + 10.0 * scale,
                hr_y + 14.0 * scale,
                11.5 * scale,
                fg_muted,
            );
            atlas.push_icon(
                draw,
                VectorIcon::WeatherCloud,
                sx + 14.0 * scale,
                hr_y + 38.0 * scale,
                18.0 * scale,
                secondary,
            );
            let ts = WeatherForecastSnapshot::format_temp(slot.temp_c, config.use_celsius);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &ts,
                sx + 10.0 * scale,
                hr_y + 68.0 * scale,
                13.0 * scale,
                fg,
            );
        }

        // Daily 7-day forecast range bars
        let d_y = hr_y + hr_h + 12.0 * scale;
        let d_h = (ah - (d_y - ay)).max(110.0 * scale);
        draw.push_rounded_rect(ax, d_y, aw, d_h, 16.0 * scale, surf_low, 1.0, outline, 0.0);
        let row_h =
            ((d_h - 20.0 * scale) / data.weather.daily.len().clamp(1, 7) as f32).min(28.0 * scale);
        for (i, day) in data.weather.daily.iter().take(7).enumerate() {
            let ry = d_y + 10.0 * scale + i as f32 * row_h;
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &day.day_label,
                ax + 18.0 * scale,
                ry + 4.0 * scale,
                12.0 * scale,
                fg,
            );
            let lo = WeatherForecastSnapshot::format_temp(day.min_c, config.use_celsius);
            let hi = WeatherForecastSnapshot::format_temp(day.max_c, config.use_celsius);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &lo,
                ax + 130.0 * scale,
                ry + 4.0 * scale,
                11.5 * scale,
                fg_muted,
            );
            let bar_x = ax + 186.0 * scale;
            let bar_w = (aw - 270.0 * scale).max(60.0);
            draw.push_progress_bar(
                bar_x,
                ry + 8.0 * scale,
                bar_w,
                6.0 * scale,
                ((day.max_c + 10.0) / 55.0).clamp(0.1, 1.0),
                false,
                surf_hi,
                primary,
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &hi,
                ax + aw - 68.0 * scale,
                ry + 4.0 * scale,
                11.5 * scale,
                fg,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_notes_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
        shadow: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let rail_w = 210.0 * scale;
        let gap = 12.0 * scale;

        // Left Note List Rail
        draw.push_rounded_rect(
            ax,
            ay,
            rail_w,
            ah,
            16.0 * scale,
            surf_low,
            1.0,
            outline,
            0.0,
        );
        let new_btn = [
            ax + 10.0 * scale,
            ay + 10.0 * scale,
            (rail_w - 26.0 * scale) * 0.62,
            30.0 * scale,
        ];
        let del_btn = [
            new_btn[0] + new_btn[2] + 6.0 * scale,
            ay + 10.0 * scale,
            (rail_w - 26.0 * scale) * 0.38,
            30.0 * scale,
        ];
        draw.push_rounded_rect(
            new_btn[0],
            new_btn[1],
            new_btn[2],
            new_btn[3],
            10.0 * scale,
            with_alpha(palette.primary_container.to_f32_array(), alpha),
            0.0,
            [0.0; 4],
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "+ New Note",
            new_btn[0] + 12.0 * scale,
            new_btn[1] + 8.0 * scale,
            11.5 * scale,
            with_alpha(palette.on_primary_container.to_f32_array(), alpha),
        );
        self.click_regions.push(ClickRegion {
            rect: new_btn,
            action: DashboardAction::NoteCreate,
        });

        draw.push_rounded_rect(
            del_btn[0],
            del_btn[1],
            del_btn[2],
            del_btn[3],
            10.0 * scale,
            surf_hi,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Del",
            del_btn[0] + 16.0 * scale,
            del_btn[1] + 8.0 * scale,
            11.5 * scale,
            fg_muted,
        );
        self.click_regions.push(ClickRegion {
            rect: del_btn,
            action: DashboardAction::NoteDeleteActive,
        });

        for (i, note) in data.notes.iter().take(9).enumerate() {
            let ny = ay + 50.0 * scale + i as f32 * 38.0 * scale;
            let rect = [ax + 10.0 * scale, ny, rail_w - 20.0 * scale, 32.0 * scale];
            let active = i == data.active_note_index;
            draw.push_rounded_rect(
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                10.0 * scale,
                if active { surf_hi } else { [0.0; 4] },
                if active { 1.0 } else { 0.0 },
                primary,
                0.0,
            );
            let title: String = note.title.chars().take(22).collect();
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &title,
                rect[0] + 10.0 * scale,
                rect[1] + 9.0 * scale,
                12.0 * scale,
                if active { fg } else { fg_muted },
            );
            self.click_regions.push(ClickRegion {
                rect,
                action: DashboardAction::NoteSelect(i),
            });
        }

        // Right Markdown Scratchpad Editor
        let ex = ax + rail_w + gap;
        let ew = aw - rail_w - gap;
        draw.push_rounded_rect(ex, ay, ew, ah, 16.0 * scale, surf_hi, 1.0, outline, shadow);
        if let Some(note) = data.notes.get(data.active_note_index) {
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &note.title,
                ex + 18.0 * scale,
                ay + 14.0 * scale,
                15.0 * scale,
                primary,
            );
            draw.push_rounded_rect(
                ex + 16.0 * scale,
                ay + 40.0 * scale,
                ew - 32.0 * scale,
                1.0,
                0.0,
                outline,
                0.0,
                [0.0; 4],
                0.0,
            );
            let line_h = 20.0 * scale;
            let max_lines = ((ah - 64.0 * scale) / line_h) as usize;
            for (li, line) in note.body.lines().take(max_lines).enumerate() {
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &line.chars().take(64).collect::<String>(),
                    ex + 18.0 * scale,
                    ay + 50.0 * scale + li as f32 * line_h,
                    12.5 * scale,
                    fg,
                );
            }
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Type directly to edit — auto-saved to notes.json",
                ex + 18.0 * scale,
                ay + ah - 22.0 * scale,
                10.5 * scale,
                fg_muted,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_wallhaven_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
        shadow: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        // Search bar + category chips
        let bar_h = 36.0 * scale;
        let search_w = aw * 0.46;
        draw.push_rounded_rect(
            ax,
            ay,
            search_w,
            bar_h,
            12.0 * scale,
            surf_low,
            1.0,
            primary,
            0.0,
        );
        atlas.push_icon(
            draw,
            VectorIcon::Search,
            ax + 10.0 * scale,
            ay + 9.0 * scale,
            16.0 * scale,
            primary,
        );
        let q_text = if self.wallhaven_query.is_empty() {
            "Type Wallhaven query + Enter..."
        } else {
            self.wallhaven_query.as_str()
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            q_text,
            ax + 34.0 * scale,
            ay + 11.0 * scale,
            12.5 * scale,
            if self.wallhaven_query.is_empty() {
                fg_muted
            } else {
                fg
            },
        );

        let cats = [
            WallhavenCategoryFilter::All,
            WallhavenCategoryFilter::General,
            WallhavenCategoryFilter::Anime,
            WallhavenCategoryFilter::Minimal,
        ];
        let mut cx = ax + search_w + 10.0 * scale;
        for cat in cats {
            let cw = 76.0 * scale;
            let rect = [cx, ay + 2.0 * scale, cw, bar_h - 4.0 * scale];
            let active = cat == self.wallhaven_category;
            draw.push_rounded_rect(
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                10.0 * scale,
                if active {
                    with_alpha(palette.primary_container.to_f32_array(), alpha)
                } else {
                    surf_low
                },
                1.0,
                if active { primary } else { outline },
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                cat.label(),
                rect[0] + 12.0 * scale,
                rect[1] + 9.0 * scale,
                11.5 * scale,
                if active {
                    with_alpha(palette.on_primary_container.to_f32_array(), alpha)
                } else {
                    fg_muted
                },
            );
            self.wh_chip_rects.push((cat, rect));
            cx += cw + 6.0 * scale;
        }

        // 2×4 Wallpaper cards grid with dominant color bands + Download & Apply trigger
        let grid_y = ay + bar_h + 12.0 * scale;
        let grid_h = (ah - bar_h - 12.0 * scale).max(140.0 * scale);
        let cols = 4usize;
        let rows = 2usize;
        let gap = 10.0 * scale;
        let card_w = (aw - gap * (cols as f32 - 1.0)) / cols as f32;
        let card_h = (grid_h - gap * (rows as f32 - 1.0)) / rows as f32;

        for (idx, entry) in data.wallhaven_entries.iter().take(8).enumerate() {
            let c = idx % cols;
            let r = idx / cols;
            let x = ax + c as f32 * (card_w + gap);
            let y = grid_y + r as f32 * (card_h + gap);
            let rect = [x, y, card_w, card_h];
            draw.push_rounded_rect(
                x,
                y,
                card_w,
                card_h,
                14.0 * scale,
                surf_hi,
                1.0,
                outline,
                shadow * 0.5,
            );

            // Dominant color swatch preview strip
            let sw_h = (card_h * 0.50).max(36.0 * scale);
            let sw_count = entry.colors.len().clamp(1, 5);
            let sw_w = (card_w - 16.0 * scale) / sw_count as f32;
            for (si, hex) in entry.colors.iter().take(5).enumerate() {
                let rgba = Rgba8::from_hex(hex)
                    .map(|c| with_alpha(c.to_f32_array(), alpha))
                    .unwrap_or(surf_low);
                draw.push_rounded_rect(
                    x + 8.0 * scale + si as f32 * sw_w,
                    y + 8.0 * scale,
                    (sw_w - 2.0).max(4.0),
                    sw_h,
                    6.0 * scale,
                    rgba,
                    0.0,
                    [0.0; 4],
                    0.0,
                );
            }
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &entry.resolution,
                x + 10.0 * scale,
                y + sw_h + 16.0 * scale,
                11.5 * scale,
                fg,
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &format!("#{}  |  {}★", entry.id, entry.favorites),
                x + 10.0 * scale,
                y + sw_h + 34.0 * scale,
                10.0 * scale,
                fg_muted,
            );
            atlas.push_icon(
                draw,
                VectorIcon::Download,
                x + card_w - 24.0 * scale,
                y + card_h - 24.0 * scale,
                14.0 * scale,
                primary,
            );
            self.click_regions.push(ClickRegion {
                rect,
                action: DashboardAction::WallhavenDownloadApply(idx),
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_terminal_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &DashboardDataContext<'_>,
        area: [f32; 4],
        scale: f32,
        alpha: f32,
        surf_low: [f32; 4],
        surf_hi: [f32; 4],
        outline: [f32; 4],
        fg: [f32; 4],
        fg_muted: [f32; 4],
        primary: [f32; 4],
    ) {
        let [ax, ay, aw, ah] = area;
        // Toolbar
        let tool_h = 30.0 * scale;
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            if data.terminal_alive {
                "Windows ConPTY  [ACTIVE]"
            } else {
                "Windows ConPTY  [STANDBY]"
            },
            ax + 4.0 * scale,
            ay + 7.0 * scale,
            11.5 * scale,
            if data.terminal_alive {
                with_alpha(palette.success.to_f32_array(), alpha)
            } else {
                fg_muted
            },
        );

        let clear_rect = [
            ax + aw - 156.0 * scale,
            ay,
            72.0 * scale,
            tool_h - 4.0 * scale,
        ];
        let restart_rect = [
            ax + aw - 78.0 * scale,
            ay,
            78.0 * scale,
            tool_h - 4.0 * scale,
        ];
        draw.push_rounded_rect(
            clear_rect[0],
            clear_rect[1],
            clear_rect[2],
            clear_rect[3],
            8.0 * scale,
            surf_hi,
            1.0,
            outline,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Clear",
            clear_rect[0] + 18.0 * scale,
            clear_rect[1] + 7.0 * scale,
            11.0 * scale,
            fg,
        );
        self.click_regions.push(ClickRegion {
            rect: clear_rect,
            action: DashboardAction::TerminalClear,
        });

        draw.push_rounded_rect(
            restart_rect[0],
            restart_rect[1],
            restart_rect[2],
            restart_rect[3],
            8.0 * scale,
            surf_hi,
            1.0,
            primary,
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Restart",
            restart_rect[0] + 14.0 * scale,
            restart_rect[1] + 7.0 * scale,
            11.0 * scale,
            primary,
        );
        self.click_regions.push(ClickRegion {
            rect: restart_rect,
            action: DashboardAction::TerminalRestart,
        });

        // Terminal ANSI viewport
        let term_y = ay + tool_h + 6.0 * scale;
        let term_h = (ah - tool_h - 46.0 * scale).max(120.0 * scale);
        let term_bg = with_alpha(
            palette.surface_container_lowest.to_f32_array(),
            0.96 * alpha,
        );
        draw.push_rounded_rect(
            ax,
            term_y,
            aw,
            term_h,
            14.0 * scale,
            term_bg,
            1.0,
            outline,
            0.0,
        );

        let line_h = 17.5 * scale;
        let max_rows = ((term_h - 16.0 * scale) / line_h) as usize;
        let start = data.terminal_rows.len().saturating_sub(max_rows);
        for (ri, row) in data.terminal_rows.iter().skip(start).enumerate() {
            let mut pen_x = ax + 12.0 * scale;
            let ry = term_y + 10.0 * scale + ri as f32 * line_h;
            for (span_text, fg_ansi) in &row.spans {
                let col = fg_ansi
                    .and_then(|idx| palette.terminal.get(usize::from(idx)))
                    .map(|c| with_alpha(c.to_f32_array(), alpha))
                    .unwrap_or(fg);
                let adv = atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    span_text,
                    pen_x,
                    ry,
                    12.0 * scale,
                    col,
                );
                pen_x += adv;
                if pen_x > ax + aw - 16.0 * scale {
                    break;
                }
            }
        }

        // Prompt command input bar
        let in_y = term_y + term_h + 8.0 * scale;
        draw.push_rounded_rect(
            ax,
            in_y,
            aw,
            32.0 * scale,
            10.0 * scale,
            surf_low,
            1.0,
            primary,
            0.0,
        );
        let prompt = format!("> {}_", self.terminal_input_line);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &prompt,
            ax + 12.0 * scale,
            in_y + 9.0 * scale,
            12.5 * scale,
            fg,
        );
    }
}

fn rect_contains(rect: [f32; 4], px: f32, py: f32) -> bool {
    rect[2] > 0.0
        && rect[3] > 0.0
        && px >= rect[0]
        && px <= rect[0] + rect[2]
        && py >= rect[1]
        && py <= rect[1] + rect[3]
}

fn with_alpha(mut rgba: [f32; 4], alpha: f32) -> [f32; 4] {
    rgba[3] *= alpha.clamp(0.0, 1.0);
    rgba
}

fn format_mmss(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn format_rate(bps: u64) -> String {
    if bps >= 1_048_576 {
        format!("{:.1} MiB/s", bps as f64 / 1_048_576.0)
    } else if bps >= 1024 {
        format!("{:.0} KiB/s", bps as f64 / 1024.0)
    } else {
        format!("{bps} B/s")
    }
}

fn month_title(year: i32, month: u32) -> String {
    let name = match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Month",
    };
    format!("{name} {year}")
}

fn days_in_calendar_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    let Some(next_first) = next else {
        return 30;
    };
    next_first.pred_opt().map(|d| d.day()).unwrap_or(30)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_gpu::PowerGovernor;
    use halcyon_services::WallhavenClient;
    use halcyon_theme::builtin_preset;

    #[test]
    fn all_seven_dashboard_tabs_emit_primitives_cleanly() {
        let palette = builtin_preset("halcyon-quartz", true);
        let budget = PowerGovernor::new(Default::default(), 120).evaluate();
        let cfg = DashboardConfig::default();
        let mut atlas = GlyphAtlas::new();
        let mut history = TelemetryHistory::new(64);
        let telemetry = TelemetrySnapshot {
            cpu_percent: 38.5,
            ram_used_bytes: 10_000_000_000,
            ram_total_bytes: 24_000_000_000,
            disk_used_percent: 62.0,
            net_rx_bytes_per_sec: 256_000,
            net_tx_bytes_per_sec: 64_000,
            ..TelemetrySnapshot::default()
        };
        history.push(&telemetry);
        let spectrum = SpectrumFrame {
            bars: vec![0.4; 32],
            beat_intensity: 0.3,
            is_audible: true,
        };
        let weather = WeatherForecastSnapshot::offline_placeholder("Dhaka");
        let wh = WallhavenClient::offline_curated_entries();
        let rows = vec![DashboardTerminalRow {
            spans: vec![("halcyon> ".into(), Some(10)), ("status".into(), None)],
        }];
        let notes = vec![NoteDocument {
            id: 1,
            title: "Wave 3".into(),
            body: "All 7 dashboard tabs live.".into(),
            updated_at: chrono::Utc::now(),
        }];
        let ctx = DashboardDataContext {
            user_name: "ShadowStriker",
            clock_primary: "21:30",
            clock_date: "Thu 03 Dec",
            telemetry: &telemetry,
            history: &history,
            power_source: PowerSource::Ac,
            gpu_mode: EffectiveRenderMode::AutoHybrid,
            gpu_adapter_name: "Intel UHD / RTX",
            media: None,
            spectrum: &spectrum,
            lyrics: &[],
            weather: &weather,
            notes: &notes,
            active_note_index: 0,
            wallhaven_entries: &wh,
            terminal_rows: &rows,
            terminal_alive: true,
        };

        let mut dash = DashboardState::new();
        for tab in DashboardState::visible_tabs(&cfg) {
            dash.open_tab(tab);
            for _ in 0..30 {
                dash.tick(0.02, 1920.0, 1080.0, 1.0, &cfg, 8.0, 8.0);
            }
            let mut draw = UiDrawList::with_capacity(128);
            dash.emit_draw_primitives(&mut draw, &mut atlas, &palette, &budget, &cfg, &ctx, 1.0);
            assert!(
                draw.len() > 10,
                "Dashboard tab {tab:?} emitted too few primitives"
            );
        }
    }
}
