//! `Win+Tab` Live Workspace Overview (`Explore` Surface Archetype) & Window Inspector Card.
//!
//! Exports exact screen-space destination rectangles (`active_thumbnail_slots`) so
//! `halcyon-win11::DwmThumbnailManager` streams zero-copy live DWM video thumbnails directly
//! inside each window card while Halcyon renders Liquid Quartz card headers, native Win32 RGBA
//! icons, workspace `1–9` switcher pills, search filtering, and the right-hand Window Inspector.

use halcyon_config::{OverviewConfig, WindowLayoutMode};
use halcyon_gpu::{RenderBudget, ShadowQuality};
use halcyon_services::fuzzy_score;
use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Snapshot of a tracked window across any virtual workspace `1..=9` for Overview & Inspector.
#[derive(Debug, Clone)]
pub struct OverviewWindowItem {
    pub hwnd_id: usize,
    pub pid: u32,
    pub title: String,
    pub process_name: String,
    pub class_name: String,
    pub workspace: u8,
    pub rect_px: [i32; 4],
    pub is_focused: bool,
    pub is_floating: bool,
    pub is_torn_off: bool,
    pub is_minimized: bool,
    pub is_pinned: bool,
}

/// Interactive action emitted when clicking or pressing keys inside `Win+Tab` Overview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverviewAction {
    SwitchWorkspace(u8),
    FocusWindow(usize),
    MoveWindowToWorkspace { hwnd_id: usize, workspace: u8 },
    ToggleWindowFloat(usize),
    ToggleWindowPin(usize),
    MinimizeWindow(usize),
    MaximizeWindow(usize),
    CloseWindow(usize),
    CloseOverview,
}

#[derive(Debug, Clone)]
struct CardLayoutHit {
    hwnd_id: usize,
    card_rect: [f32; 4],
    thumb_rect: [f32; 4],
}

#[derive(Debug, Clone)]
struct ButtonHit {
    rect: [f32; 4],
    action: OverviewAction,
}

/// Stateful `Win+Tab` Live Workspace Overview controller.
pub struct OverviewState {
    pub open: bool,
    pub query: String,
    pub filter_workspace: Option<u8>,
    pub selected_hwnd: Option<usize>,
    pub hovered_hwnd: Option<usize>,
    pub open_spring: Spring1D,
    pub container_rect: [f32; 4],
    card_hits: Vec<CardLayoutHit>,
    button_hits: Vec<ButtonHit>,
    ws_pill_hits: Vec<(Option<u8>, [f32; 4])>,
}

impl Default for OverviewState {
    fn default() -> Self {
        Self::new()
    }
}

impl OverviewState {
    /// Creates a closed Overview overlay with responsive spring physics.
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: false,
            query: String::new(),
            filter_workspace: None,
            selected_hwnd: None,
            hovered_hwnd: None,
            open_spring: Spring1D::new(0.0, 260.0, 26.0),
            container_rect: [0.0; 4],
            card_hits: Vec::new(),
            button_hits: Vec::new(),
            ws_pill_hits: Vec::new(),
        }
    }

    /// Returns whether Overview is logically open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Returns `true` while Overview is visible or animating out.
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.open || self.open_spring.value > 0.02
    }

    /// Toggles Overview visibility, optionally focusing the active workspace initially.
    pub fn toggle(&mut self, active_workspace: u8) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.query.clear();
            self.filter_workspace = Some(active_workspace);
            self.open_spring.set_target(1.0);
        }
    }

    /// Closes Overview smoothly.
    pub fn close(&mut self) {
        self.open = false;
        self.open_spring.set_target(0.0);
    }

    /// Appends printable search filter characters while Overview is open.
    pub fn push_char(&mut self, ch: char) {
        if self.open && !ch.is_control() && self.query.len() < 48 {
            self.query.push(ch);
        }
    }

    /// Handles keyboard navigation (`Esc`, `Backspace`, `Enter`, `Tab`, `1..=9`) inside Overview.
    pub fn handle_key_down(&mut self, vk: u16) -> Option<OverviewAction> {
        if !self.open {
            return None;
        }
        match vk {
            0x1B => {
                self.close();
                Some(OverviewAction::CloseOverview)
            }
            0x08 => {
                self.query.pop();
                None
            }
            0x0D => {
                let target = self
                    .selected_hwnd
                    .or_else(|| self.card_hits.first().map(|c| c.hwnd_id));
                self.close();
                target.map(OverviewAction::FocusWindow)
            }
            0x09 | 0x27 => {
                if !self.card_hits.is_empty() {
                    let cur_idx = self
                        .selected_hwnd
                        .and_then(|id| self.card_hits.iter().position(|c| c.hwnd_id == id))
                        .unwrap_or(0);
                    let next = (cur_idx + 1) % self.card_hits.len();
                    self.selected_hwnd = Some(self.card_hits[next].hwnd_id);
                }
                None
            }
            0x25 => {
                if !self.card_hits.is_empty() {
                    let cur_idx = self
                        .selected_hwnd
                        .and_then(|id| self.card_hits.iter().position(|c| c.hwnd_id == id))
                        .unwrap_or(0);
                    let prev = if cur_idx == 0 {
                        self.card_hits.len() - 1
                    } else {
                        cur_idx - 1
                    };
                    self.selected_hwnd = Some(self.card_hits[prev].hwnd_id);
                }
                None
            }
            _ => None,
        }
    }

    /// Returns live destination pixel rects `(hwnd_id, [left, top, right, bottom], opacity)`
    /// for `halcyon-win11::DwmThumbnailManager` (in overlay client coordinates).
    #[must_use]
    pub fn active_thumbnail_slots(&self) -> Vec<(usize, [i32; 4], u8)> {
        if !self.open || self.open_spring.value < 0.35 {
            return Vec::new();
        }
        let opacity = ((self.open_spring.value.clamp(0.0, 1.0)) * 255.0).round() as u8;
        self.card_hits
            .iter()
            .map(|c| {
                (
                    c.hwnd_id,
                    [
                        c.thumb_rect[0].round() as i32,
                        c.thumb_rect[1].round() as i32,
                        (c.thumb_rect[0] + c.thumb_rect[2]).round() as i32,
                        (c.thumb_rect[1] + c.thumb_rect[3]).round() as i32,
                    ],
                    opacity,
                )
            })
            .collect()
    }

    /// Steps Overview animation and recomputes card & inspector hit rectangles.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_and_layout(
        &mut self,
        dt_secs: f32,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        config: &OverviewConfig,
        workspace_count: u8,
        windows: &[OverviewWindowItem],
    ) -> bool {
        let moving = self.open_spring.step(dt_secs);
        let scale = dpi_scale.clamp(1.0, 4.0);
        let p = self.open_spring.value.clamp(0.0, 1.0);

        let margin_x = (screen_w * 0.06).max(48.0 * scale);
        let margin_y = (screen_h * 0.07).max(52.0 * scale);
        let full_w = (screen_w - margin_x * 2.0).max(520.0 * scale);
        let full_h = (screen_h - margin_y * 2.0).max(380.0 * scale);
        let slide_y = (1.0 - p) * 28.0 * scale;
        self.container_rect = [margin_x, margin_y + slide_y, full_w, full_h];

        self.card_hits.clear();
        self.ws_pill_hits.clear();
        self.button_hits.clear();

        if !self.is_rendered() || !config.enabled {
            return moving;
        }

        let [cx, cy, cw, ch] = self.container_rect;
        let pad = 18.0 * scale;

        // Top workspace pills ("All" + 1..=workspace_count)
        let mut px = cx + pad;
        let py = cy + pad;
        let pill_h = 30.0 * scale;
        let all_w = 52.0 * scale;
        self.ws_pill_hits.push((None, [px, py, all_w, pill_h]));
        px += all_w + 6.0 * scale;
        for ws in 1..=workspace_count.clamp(1, 9) {
            let pw = 34.0 * scale;
            self.ws_pill_hits.push((Some(ws), [px, py, pw, pill_h]));
            px += pw + 5.0 * scale;
        }

        // Filtered window list
        let filtered = self.filtered_windows(windows);
        if let Some(sel) = self.selected_hwnd {
            if !filtered.iter().any(|w| w.hwnd_id == sel) {
                self.selected_hwnd = filtered.first().map(|w| w.hwnd_id);
            }
        } else {
            self.selected_hwnd = filtered
                .iter()
                .find(|w| w.is_focused)
                .or_else(|| filtered.first())
                .map(|w| w.hwnd_id);
        }

        let inspector_w = if config.show_window_inspector {
            (286.0 * scale).min(cw * 0.30)
        } else {
            0.0
        };
        let grid_x = cx + pad;
        let grid_y = cy + pad + pill_h + 18.0 * scale;
        let grid_w = (cw
            - pad * 2.0
            - if inspector_w > 0.0 {
                inspector_w + 14.0 * scale
            } else {
                0.0
            })
        .max(240.0);
        let grid_h = (ch - (grid_y - cy) - pad).max(160.0);

        let count = filtered.len().min(12);
        let cols: usize = match count {
            0..=1 => 1,
            2..=4 => 2,
            5..=9 => 3,
            _ => 4,
        };
        let rows = count.div_ceil(cols).max(1);
        let gap = 14.0 * scale;
        let cell_w = ((grid_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(120.0);
        let cell_h = ((grid_h - gap * (rows.saturating_sub(1) as f32)) / rows as f32).max(96.0);
        let header_h = 30.0 * scale;

        for (i, win) in filtered.iter().take(12).enumerate() {
            let col = i % cols;
            let row = i / cols;
            let x = grid_x + col as f32 * (cell_w + gap);
            let y = grid_y + row as f32 * (cell_h + gap);
            let thumb_pad = 8.0 * scale;
            let thumb_rect = [
                x + thumb_pad,
                y + header_h + 4.0 * scale,
                (cell_w - thumb_pad * 2.0).max(40.0),
                (cell_h - header_h - thumb_pad - 4.0 * scale).max(40.0),
            ];
            self.card_hits.push(CardLayoutHit {
                hwnd_id: win.hwnd_id,
                card_rect: [x, y, cell_w, cell_h],
                thumb_rect,
            });
        }

        // Populate inspector action button hit rectangles for the selected window
        if config.show_window_inspector {
            if let Some(sel_id) = self.selected_hwnd {
                let ix = grid_x + grid_w + 14.0 * scale;
                let iy = grid_y;
                let btn_w = (inspector_w - 28.0 * scale) * 0.5 - 4.0 * scale;
                let btn_h = 30.0 * scale;

                // Workspace move pills 1..=workspace_count
                let mut wx = ix + 14.0 * scale;
                let wy = iy + 184.0 * scale;
                let ws_sz = 24.0 * scale;
                for ws in 1..=workspace_count.clamp(1, 9) {
                    if wx + ws_sz > ix + inspector_w - 10.0 * scale {
                        break;
                    }
                    self.button_hits.push(ButtonHit {
                        rect: [wx, wy, ws_sz, ws_sz],
                        action: OverviewAction::MoveWindowToWorkspace {
                            hwnd_id: sel_id,
                            workspace: ws,
                        },
                    });
                    wx += ws_sz + 4.0 * scale;
                }

                // 6 inspector control buttons (2 columns x 3 rows)
                let actions = [
                    OverviewAction::FocusWindow(sel_id),
                    OverviewAction::ToggleWindowFloat(sel_id),
                    OverviewAction::ToggleWindowPin(sel_id),
                    OverviewAction::MinimizeWindow(sel_id),
                    OverviewAction::MaximizeWindow(sel_id),
                    OverviewAction::CloseWindow(sel_id),
                ];
                let base_y = iy + 228.0 * scale;
                for (idx, act) in actions.into_iter().enumerate() {
                    let col = (idx % 2) as f32;
                    let row = (idx / 2) as f32;
                    let bx = ix + 14.0 * scale + col * (btn_w + 8.0 * scale);
                    let by = base_y + row * (btn_h + 8.0 * scale);
                    self.button_hits.push(ButtonHit {
                        rect: [bx, by, btn_w, btn_h],
                        action: act,
                    });
                }
            }
        }

        moving
    }

    fn filtered_windows<'a>(
        &self,
        windows: &'a [OverviewWindowItem],
    ) -> Vec<&'a OverviewWindowItem> {
        let q = self.query.trim();
        let mut out: Vec<(i32, &'a OverviewWindowItem)> = windows
            .iter()
            .filter(|w| {
                self.filter_workspace
                    .is_none_or(|ws| w.workspace == ws || w.is_pinned)
            })
            .filter_map(|w| {
                if q.is_empty() {
                    Some((if w.is_focused { 100 } else { 0 }, w))
                } else {
                    let best = fuzzy_score(q, &w.title)
                        .into_iter()
                        .chain(fuzzy_score(q, &w.process_name))
                        .max();
                    best.map(|s| (s, w))
                }
            })
            .collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.0));
        out.into_iter().map(|(_, w)| w).collect()
    }

    /// Updates hovered window card on pointer move.
    pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool {
        if !self.open {
            return false;
        }
        let next = self
            .card_hits
            .iter()
            .find(|c| rect_contains(c.card_rect, px, py))
            .map(|c| c.hwnd_id);
        if next != self.hovered_hwnd {
            self.hovered_hwnd = next;
            if let Some(id) = next {
                self.selected_hwnd = Some(id);
            }
            true
        } else {
            false
        }
    }

    /// Handles left-click on workspace pills, window cards, or Window Inspector action buttons.
    pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<OverviewAction> {
        if !self.open {
            return None;
        }
        if !rect_contains(self.container_rect, px, py) {
            self.close();
            return Some(OverviewAction::CloseOverview);
        }

        for &(ws_opt, rect) in &self.ws_pill_hits {
            if rect_contains(rect, px, py) {
                self.filter_workspace = ws_opt;
                return ws_opt.map(OverviewAction::SwitchWorkspace);
            }
        }

        for btn in &self.button_hits {
            if rect_contains(btn.rect, px, py) {
                let act = btn.action.clone();
                if matches!(act, OverviewAction::FocusWindow(_)) {
                    self.close();
                }
                return Some(act);
            }
        }

        let clicked_hwnd = self
            .card_hits
            .iter()
            .find(|card| rect_contains(card.card_rect, px, py))
            .map(|card| card.hwnd_id);
        if let Some(hwnd_id) = clicked_hwnd {
            self.selected_hwnd = Some(hwnd_id);
            self.close();
            return Some(OverviewAction::FocusWindow(hwnd_id));
        }

        None
    }

    /// Registers the Overview Liquid Quartz container into the GPU SDF & `WM_NCHITTEST` hit scene.
    pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>) {
        if !self.is_rendered() {
            return;
        }
        let [x, y, w, h] = self.container_rect;
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let r = 22.0 * dpi_scale.clamp(1.0, 4.0);
        out.push(HitRect {
            center_x: x + w * 0.5,
            center_y: y + h * 0.5,
            half_w: w * 0.5,
            half_h: h * 0.5,
            radii: [r; 4],
        });
    }

    /// Emits batched GPU primitives for Workspace pills, live DWM card frames, and Window Inspector.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &OverviewConfig,
        active_workspace: u8,
        active_layout: WindowLayoutMode,
        windows: &[OverviewWindowItem],
        dpi_scale: f32,
    ) {
        if !self.is_rendered() || !config.enabled {
            return;
        }
        let scale = dpi_scale.clamp(1.0, 4.0);
        let alpha = self.open_spring.value.clamp(0.0, 1.0);
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 12.0 * scale,
        };

        let [cx, cy, cw, ch] = self.container_rect;
        let card_bg = palette.surface_container_high.to_f32_array();
        let card_low = palette.surface_container_low.to_f32_array();
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let error_col = palette.error.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let on_primary = palette.on_primary.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();

        // Top workspace pills
        for &(ws_opt, [px, py, pw, ph]) in &self.ws_pill_hits {
            let selected = self.filter_workspace == ws_opt;
            let is_active = ws_opt == Some(active_workspace);
            let fill = if selected {
                [primary[0], primary[1], primary[2], 0.92 * alpha]
            } else {
                [card_bg[0], card_bg[1], card_bg[2], 0.78 * alpha]
            };
            let border = if is_active {
                [primary[0], primary[1], primary[2], 0.85 * alpha]
            } else {
                [outline[0], outline[1], outline[2], 0.35 * alpha]
            };
            draw.push_rounded_rect(px, py, pw, ph, 10.0 * scale, fill, 1.0, border, 0.0);
            let lbl = match ws_opt {
                None => "All".to_string(),
                Some(n) => n.to_string(),
            };
            let (tw, th) = atlas.measure_text(FontFace::MonoTabular, &lbl, 12.0 * scale);
            let tcol = if selected { on_primary } else { fg };
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &lbl,
                px + (pw - tw) * 0.5,
                py + (ph - th) * 0.5,
                12.0 * scale,
                [tcol[0], tcol[1], tcol[2], alpha],
            );
        }

        // Right header search/filter & layout badge
        let badge_txt = format!(
            "{active_layout:?}  |  Filter: {}",
            if self.query.is_empty() {
                "type to search..."
            } else {
                &self.query
            }
        );
        let (bw, bh) = atlas.measure_text(FontFace::DisplaySans, &badge_txt, 12.0 * scale);
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &badge_txt,
            (cx + cw - bw - 20.0 * scale).max(cx + 380.0 * scale),
            cy + 20.0 * scale + (24.0 * scale - bh) * 0.5,
            12.0 * scale,
            [muted[0], muted[1], muted[2], alpha],
        );

        // Window preview cards (DwmThumbnailManager streams live video inside `thumb_rect`)
        for card in &self.card_hits {
            let Some(win) = windows.iter().find(|w| w.hwnd_id == card.hwnd_id) else {
                continue;
            };
            let [x, y, w, h] = card.card_rect;
            let is_sel = self.selected_hwnd == Some(win.hwnd_id);
            let border = if is_sel {
                [primary[0], primary[1], primary[2], 0.92 * alpha]
            } else {
                [outline[0], outline[1], outline[2], 0.40 * alpha]
            };

            draw.push_rounded_rect(
                x,
                y,
                w,
                h,
                14.0 * scale,
                [card_low[0], card_low[1], card_low[2], 0.72 * alpha],
                if is_sel { 1.6 } else { 1.0 },
                border,
                if is_sel { shadow } else { 0.0 },
            );

            // Header bar with native RGBA Win32 icon (or geometric fallback) + title + WS pill
            let icon_sz = 16.0 * scale;
            let hwnd_key = format!("hwnd:{}", win.hwnd_id);
            let proc_key = format!("app:{}", win.process_name.to_ascii_lowercase());
            if let Some(uv) = sprites
                .uv_for(&hwnd_key)
                .or_else(|| sprites.uv_for(&proc_key))
            {
                draw.push_sprite_quad(
                    x + 10.0 * scale,
                    y + 7.0 * scale,
                    icon_sz,
                    icon_sz,
                    uv,
                    [1.0, 1.0, 1.0, alpha],
                );
            } else {
                let fallback_icon = if win.is_floating {
                    VectorIcon::LayoutFloating
                } else {
                    VectorIcon::LayoutTiling
                };
                atlas.push_icon(
                    draw,
                    fallback_icon,
                    x + 10.0 * scale,
                    y + 7.0 * scale,
                    icon_sz,
                    [primary[0], primary[1], primary[2], alpha],
                );
            }

            let title = truncate_text(&win.title, 28);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &title,
                x + 32.0 * scale,
                y + 8.0 * scale,
                12.0 * scale,
                [fg[0], fg[1], fg[2], alpha],
            );

            let tag = if win.is_torn_off {
                format!("W{} FLOAT", win.workspace)
            } else {
                format!("W{}", win.workspace)
            };
            let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &tag, 10.0 * scale);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &tag,
                x + w - tw - 10.0 * scale,
                y + 9.0 * scale,
                10.0 * scale,
                [secondary[0], secondary[1], secondary[2], alpha],
            );

            // Subtle viewport frame around the live DWM thumbnail slot
            let [tx, ty, tw_box, th_box] = card.thumb_rect;
            draw.push_rounded_rect(
                tx,
                ty,
                tw_box,
                th_box,
                8.0 * scale,
                [0.04, 0.05, 0.08, 0.40 * alpha],
                1.0,
                [outline[0], outline[1], outline[2], 0.25 * alpha],
                0.0,
            );
        }

        if self.card_hits.is_empty() {
            let empty_msg = "No matching windows on this workspace";
            let (ew, _) = atlas.measure_text(FontFace::DisplaySans, empty_msg, 14.0 * scale);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                empty_msg,
                cx + (cw - ew) * 0.42,
                cy + ch * 0.5,
                14.0 * scale,
                [muted[0], muted[1], muted[2], alpha],
            );
        }

        // Right-hand Window Inspector Panel
        if config.show_window_inspector {
            let inspector_w = (286.0 * scale).min(cw * 0.30);
            let pad = 18.0 * scale;
            let ix = cx + cw - pad - inspector_w;
            let iy = cy + pad + 48.0 * scale;
            let ih = (ch - pad * 2.0 - 48.0 * scale).max(200.0);

            draw.push_rounded_rect(
                ix,
                iy,
                inspector_w,
                ih,
                16.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.86 * alpha],
                1.0,
                [outline[0], outline[1], outline[2], 0.42 * alpha],
                0.0,
            );

            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Window Inspector",
                ix + 14.0 * scale,
                iy + 12.0 * scale,
                13.5 * scale,
                [primary[0], primary[1], primary[2], alpha],
            );

            if let Some(win) = self
                .selected_hwnd
                .and_then(|id| windows.iter().find(|w| w.hwnd_id == id))
            {
                let lines = [
                    format!("Title: {}", truncate_text(&win.title, 24)),
                    format!("Proc : {}", truncate_text(&win.process_name, 24)),
                    format!("Class: {}", truncate_text(&win.class_name, 24)),
                    format!("HWND : 0x{:X}   PID: {}", win.hwnd_id, win.pid),
                    format!(
                        "Geom : {},{}  {}x{}",
                        win.rect_px[0],
                        win.rect_px[1],
                        win.rect_px[2] - win.rect_px[0],
                        win.rect_px[3] - win.rect_px[1]
                    ),
                    format!(
                        "State: {}  {}",
                        if win.is_torn_off {
                            "Tear-Off Float"
                        } else if win.is_floating {
                            "Floating"
                        } else {
                            "Tiled"
                        },
                        if win.is_pinned { "[Pinned]" } else { "" }
                    ),
                ];
                for (idx, text) in lines.iter().enumerate() {
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        text,
                        ix + 14.0 * scale,
                        iy + (40.0 + idx as f32 * 20.0) * scale,
                        10.5 * scale,
                        [fg[0], fg[1], fg[2], alpha],
                    );
                }

                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    "Move to Workspace",
                    ix + 14.0 * scale,
                    iy + 164.0 * scale,
                    11.0 * scale,
                    [muted[0], muted[1], muted[2], alpha],
                );

                for btn in &self.button_hits {
                    let [bx, by, bw_b, bh_b] = btn.rect;
                    let (label, is_danger, is_highlight) = match &btn.action {
                        OverviewAction::MoveWindowToWorkspace { workspace, .. } => {
                            (workspace.to_string(), false, *workspace == win.workspace)
                        }
                        OverviewAction::FocusWindow(_) => ("Focus".to_string(), false, true),
                        OverviewAction::ToggleWindowFloat(_) => (
                            if win.is_floating { "Re-Tile" } else { "Float" }.to_string(),
                            false,
                            false,
                        ),
                        OverviewAction::ToggleWindowPin(_) => (
                            if win.is_pinned { "Unpin" } else { "Pin All" }.to_string(),
                            false,
                            win.is_pinned,
                        ),
                        OverviewAction::MinimizeWindow(_) => ("Minimize".to_string(), false, false),
                        OverviewAction::MaximizeWindow(_) => ("Maximize".to_string(), false, false),
                        OverviewAction::CloseWindow(_) => ("Close".to_string(), true, false),
                        _ => (String::new(), false, false),
                    };
                    let fill = if is_danger {
                        [error_col[0], error_col[1], error_col[2], 0.24 * alpha]
                    } else if is_highlight {
                        [primary[0], primary[1], primary[2], 0.85 * alpha]
                    } else {
                        [card_low[0], card_low[1], card_low[2], 0.88 * alpha]
                    };
                    let tcol = if is_danger {
                        error_col
                    } else if is_highlight {
                        on_primary
                    } else {
                        fg
                    };
                    draw.push_rounded_rect(
                        bx,
                        by,
                        bw_b,
                        bh_b,
                        8.0 * scale,
                        fill,
                        1.0,
                        [outline[0], outline[1], outline[2], 0.35 * alpha],
                        0.0,
                    );
                    let (tw, th) = atlas.measure_text(FontFace::DisplaySans, &label, 11.0 * scale);
                    atlas.push_text(
                        draw,
                        FontFace::DisplaySans,
                        &label,
                        bx + (bw_b - tw) * 0.5,
                        by + (bh_b - th) * 0.5,
                        11.0 * scale,
                        [tcol[0], tcol[1], tcol[2], alpha],
                    );
                }
            }
        }
    }
}

fn rect_contains(rect: [f32; 4], px: f32, py: f32) -> bool {
    px >= rect[0] && px <= rect[0] + rect[2] && py >= rect[1] && py <= rect[1] + rect[3]
}

fn truncate_text(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn computes_dwm_thumbnail_slots_and_inspector_actions() {
        let mut ov = OverviewState::new();
        ov.toggle(1);
        let cfg = OverviewConfig::default();
        let wins = vec![
            OverviewWindowItem {
                hwnd_id: 1001,
                pid: 42,
                title: "Visual Studio Code".into(),
                process_name: "code.exe".into(),
                class_name: "Chrome_WidgetWin_1".into(),
                workspace: 1,
                rect_px: [0, 0, 1280, 720],
                is_focused: true,
                is_floating: false,
                is_torn_off: false,
                is_minimized: false,
                is_pinned: false,
            },
            OverviewWindowItem {
                hwnd_id: 1002,
                pid: 84,
                title: "Windows Terminal".into(),
                process_name: "wt.exe".into(),
                class_name: "CASCADIA_HOSTING_WINDOW_CLASS".into(),
                workspace: 1,
                rect_px: [100, 100, 900, 600],
                is_focused: false,
                is_floating: true,
                is_torn_off: true,
                is_minimized: false,
                is_pinned: false,
            },
        ];
        for _ in 0..40 {
            ov.tick_and_layout(0.016, 1920.0, 1080.0, 1.0, &cfg, 9, &wins);
        }
        let slots = ov.active_thumbnail_slots();
        assert_eq!(slots.len(), 2);
        assert!(slots[0].1[2] > slots[0].1[0] && slots[0].1[3] > slots[0].1[1]);
    }
}
