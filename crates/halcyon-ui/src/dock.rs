//! Independent Magnifying / Island / Intellihide macOS Dock with exact Caelestia v2
//! raised-cosine parabolic magnification, window-dodge Intellihide, and wheel overflow scrolling.

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use halcyon_config::{DockConfig, ScreenEdge};
use halcyon_gpu::{RenderBudget, ShadowQuality};
use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Decoupled snapshot of a live Windows 11 window fed into the Dock for pinning & Intellihide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockWindowSnapshot {
    pub hwnd_id: usize,
    pub title: String,
    pub app_id: String,
    /// `[left, top, right, bottom]` in monitor-local pixels.
    pub rect_px: [i32; 4],
    pub is_focused: bool,
    pub is_minimized: bool,
}

/// Visual state for one pinned or running Dock item.
#[derive(Debug, Clone)]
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

/// Action emitted when the user clicks a Dock icon or the optional Launcher icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockAction {
    ToggleLauncher,
    ActivateWindow(usize),
    LaunchPinnedApp(String),
}

/// Stateful Magnifying / Island / Intellihide Dock controller.
#[derive(Debug, Clone)]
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

impl Default for DockState {
    fn default() -> Self {
        Self::new()
    }
}

impl DockState {
    /// Creates an initialized Dock controller.
    #[must_use]
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            show_launcher_icon: true,
            fixed_length_percent: None,
            reveal_delay_ms: 80,
            scroll_offset: 0.0,
            max_scroll: 0.0,
            reveal_spring: Spring1D::new(1.0, 340.0, 30.0),
            dodging: false,
            pointer_in_reach: false,
            pointer_over_dock: false,
            reveal_active: false,
            hovered_index: None,
            pointer_pos: None,
            dock_rect: [0.0; 4],
            launcher_rect: None,
            reveal_deadline: None,
            unhover_deadline: None,
        }
    }

    /// Reconciles `config.pinned_apps` with live Windows 11 `windows`, preserving spring states.
    pub fn sync_windows(&mut self, config: &DockConfig, windows: &[DockWindowSnapshot]) {
        let mut next: Vec<DockItemState> =
            Vec::with_capacity(config.pinned_apps.len() + windows.len());
        let mut claimed = vec![false; windows.len()];

        for pinned in &config.pinned_apps {
            let needle = pinned.trim().to_ascii_lowercase();
            let mut matched_ids = Vec::new();
            let mut focused = false;
            let mut minimized_all = true;

            for (idx, w) in windows.iter().enumerate() {
                if !claimed[idx]
                    && (w.app_id.to_ascii_lowercase().contains(&needle)
                        || w.title.to_ascii_lowercase().contains(&needle))
                {
                    claimed[idx] = true;
                    matched_ids.push(w.hwnd_id);
                    focused |= w.is_focused;
                    if !w.is_minimized {
                        minimized_all = false;
                    }
                }
            }

            let prev_spring = self
                .items
                .iter()
                .find(|it| it.app_id.eq_ignore_ascii_case(pinned))
                .map(|it| it.scale_spring)
                .unwrap_or_else(|| Spring1D::new(1.0, 460.0, 32.0));

            next.push(DockItemState {
                app_id: pinned.clone(),
                label: display_name_for_app(pinned),
                pinned: true,
                all_minimized: !matched_ids.is_empty() && minimized_all,
                window_ids: matched_ids,
                is_focused: focused,
                scale_spring: prev_spring,
                rect: [0.0; 4],
            });
        }

        // Append unpinned running applications grouped by `app_id`.
        for (idx, w) in windows.iter().enumerate() {
            if claimed[idx] {
                continue;
            }
            if let Some(existing) = next
                .iter_mut()
                .find(|it| !it.pinned && it.app_id.eq_ignore_ascii_case(&w.app_id))
            {
                existing.window_ids.push(w.hwnd_id);
                existing.is_focused |= w.is_focused;
                if !w.is_minimized {
                    existing.all_minimized = false;
                }
            } else {
                let prev_spring = self
                    .items
                    .iter()
                    .find(|it| it.app_id.eq_ignore_ascii_case(&w.app_id))
                    .map(|it| it.scale_spring)
                    .unwrap_or_else(|| Spring1D::new(1.0, 460.0, 32.0));
                next.push(DockItemState {
                    app_id: w.app_id.clone(),
                    label: display_name_for_app(&w.app_id),
                    pinned: false,
                    window_ids: vec![w.hwnd_id],
                    is_focused: w.is_focused,
                    all_minimized: w.is_minimized,
                    scale_spring: prev_spring,
                    rect: [0.0; 4],
                });
            }
        }

        self.items = next;
    }

    /// Evaluates Intellihide ("Dodge Windows"), raised-cosine magnification targets, and springs.
    /// Returns `true` if any animation is actively moving.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_secs: f32,
        now: Instant,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        config: &DockConfig,
        windows: &[DockWindowSnapshot],
        fullscreen_active: bool,
    ) -> bool {
        if !config.enabled {
            self.dock_rect = [0.0; 4];
            self.launcher_rect = None;
            return false;
        }

        let scale = dpi_scale.clamp(1.0, 4.0);
        let item_size = (config.icon_size_px.clamp(24.0, 72.0) * scale).round();
        let padding = (10.0 * scale).round();
        let spacing = (8.0 * scale).round();
        let island_margin = if config.detached_island {
            (10.0 * scale).round()
        } else {
            0.0
        };
        let thickness = item_size + padding * 2.0;
        let horizontal = matches!(config.edge, ScreenEdge::Bottom | ScreenEdge::Top);

        // Compute Intellihide dodge zone along the configured edge.
        let dodge_rect =
            compute_dodge_rect(screen_w, screen_h, config.edge, thickness + island_margin);
        self.dodging = config.intellihide
            && windows
                .iter()
                .any(|w| !w.is_minimized && rects_overlap(w.rect_px, dodge_rect));

        // Handle reveal & 400ms unhover timers cleanly.
        if self
            .reveal_deadline
            .is_some_and(|deadline| now >= deadline && self.pointer_in_reach)
        {
            self.reveal_active = true;
            self.reveal_deadline = None;
        }
        if self.unhover_deadline.is_some_and(|deadline| {
            now >= deadline && !self.pointer_in_reach && !self.pointer_over_dock
        }) {
            self.reveal_active = false;
            self.unhover_deadline = None;
        }

        let should_show =
            !fullscreen_active && (!self.dodging || self.reveal_active || self.pointer_over_dock);
        self.reveal_spring
            .set_target(if should_show { 1.0 } else { 0.0 });
        let mut animating = self.reveal_spring.step(dt_secs);

        // Compute dock length (content-fitted vs fixed percentage) & scroll clamp.
        let total_slots = self.items.len() + usize::from(self.show_launcher_icon);
        let content_span = if total_slots == 0 {
            item_size
        } else {
            total_slots as f32 * item_size + (total_slots.saturating_sub(1) as f32) * spacing
        };
        let full_axis =
            if horizontal { screen_w } else { screen_h } - island_margin * 2.0 - 32.0 * scale;
        let target_len = match self.fixed_length_percent {
            Some(pct) => (full_axis * (pct.clamp(10.0, 100.0) / 100.0)).round(),
            None => (content_span + padding * 2.0).min(full_axis),
        }
        .max(thickness);

        self.max_scroll = (content_span + padding * 2.0 - target_len).max(0.0);
        self.scroll_offset = self.scroll_offset.clamp(0.0, self.max_scroll);

        let rev = self.reveal_spring.value.clamp(0.0, 1.0);
        let slide_off = (1.0 - rev) * (thickness + island_margin + 8.0 * scale);

        self.dock_rect = match config.edge {
            ScreenEdge::Bottom => [
                (screen_w - target_len) * 0.5,
                screen_h - thickness - island_margin + slide_off,
                target_len,
                thickness,
            ],
            ScreenEdge::Top => [
                (screen_w - target_len) * 0.5,
                island_margin - slide_off,
                target_len,
                thickness,
            ],
            ScreenEdge::Left => [
                island_margin - slide_off,
                (screen_h - target_len) * 0.5,
                thickness,
                target_len,
            ],
            ScreenEdge::Right => [
                screen_w - thickness - island_margin + slide_off,
                (screen_h - target_len) * 0.5,
                thickness,
                target_len,
            ],
        };

        // Lay out Launcher icon + Dock items and apply exact raised-cosine magnification.
        let mut cursor = (if horizontal {
            self.dock_rect[0]
        } else {
            self.dock_rect[1]
        }) + padding
            - self.scroll_offset;
        let cross = (if horizontal {
            self.dock_rect[1]
        } else {
            self.dock_rect[0]
        }) + padding;

        if self.show_launcher_icon {
            self.launcher_rect = Some(if horizontal {
                [cursor, cross, item_size, item_size]
            } else {
                [cross, cursor, item_size, item_size]
            });
            cursor += item_size + spacing;
        } else {
            self.launcher_rect = None;
        }

        let max_mag = config.magnification_scale.clamp(1.0, 2.0);
        let cursor_primary = self.pointer_pos.and_then(|(px, py)| {
            if self.pointer_over_dock {
                Some(if horizontal { px } else { py })
            } else {
                None
            }
        });

        self.hovered_index = None;
        for (idx, item) in self.items.iter_mut().enumerate() {
            let item_start = cursor;
            let item_end = cursor + item_size;
            let target_scale = match cursor_primary {
                Some(cpos) if max_mag > 1.001 => {
                    if cpos >= item_start - spacing * 0.5 && cpos <= item_end + spacing * 0.5 {
                        self.hovered_index = Some(idx);
                    }
                    compute_raised_cosine_magnification(
                        cpos, item_start, item_end, item_size, spacing, max_mag,
                    )
                }
                Some(cpos) => {
                    if cpos >= item_start - spacing * 0.5 && cpos <= item_end + spacing * 0.5 {
                        self.hovered_index = Some(idx);
                    }
                    1.0
                }
                None => 1.0,
            };

            item.scale_spring.set_target(target_scale);
            animating |= item.scale_spring.step(dt_secs);

            let s = item.scale_spring.value.clamp(1.0, max_mag);
            let drawn = item_size * s;
            let shift = (drawn - item_size) * 0.5;

            item.rect = match config.edge {
                ScreenEdge::Bottom => [
                    item_start - shift,
                    cross - (drawn - item_size),
                    drawn,
                    drawn,
                ],
                ScreenEdge::Top => [item_start - shift, cross, drawn, drawn],
                ScreenEdge::Left => [cross, item_start - shift, drawn, drawn],
                ScreenEdge::Right => [
                    cross - (drawn - item_size),
                    item_start - shift,
                    drawn,
                    drawn,
                ],
            };

            cursor += item_size + spacing;
        }

        animating
    }

    /// Updates pointer hover / edge reach state for Intellihide and magnification.
    pub fn handle_pointer_move(
        &mut self,
        px: f32,
        py: f32,
        screen_w: f32,
        screen_h: f32,
        config: &DockConfig,
        now: Instant,
    ) -> bool {
        self.pointer_pos = Some((px, py));
        let reach_px = 4.0;
        let in_reach = match config.edge {
            ScreenEdge::Bottom => py >= screen_h - reach_px,
            ScreenEdge::Top => py <= reach_px,
            ScreenEdge::Left => px <= reach_px,
            ScreenEdge::Right => px >= screen_w - reach_px,
        };

        let [dx, dy, dw, dh] = self.dock_rect;
        let over_dock =
            dw > 1.0 && dh > 1.0 && px >= dx && px <= dx + dw && py >= dy && py <= dy + dh;

        let changed =
            in_reach != self.pointer_in_reach || over_dock != self.pointer_over_dock || over_dock;
        self.pointer_in_reach = in_reach;
        self.pointer_over_dock = over_dock;

        if in_reach || over_dock {
            self.unhover_deadline = None;
            if !self.reveal_active {
                if self.reveal_delay_ms == 0 || over_dock {
                    self.reveal_active = true;
                    self.reveal_deadline = None;
                } else if self.reveal_deadline.is_none() {
                    self.reveal_deadline = Some(now + Duration::from_millis(self.reveal_delay_ms));
                }
            }
        } else {
            self.reveal_deadline = None;
            if self.reveal_active && self.unhover_deadline.is_none() {
                self.unhover_deadline = Some(now + Duration::from_millis(400));
            }
        }

        changed
    }

    /// Handles mouse-wheel scrolling across overflowed Dock items.
    pub fn handle_wheel(&mut self, px: f32, py: f32, delta_y: f32, config: &DockConfig) -> bool {
        let [dx, dy, dw, dh] = self.dock_rect;
        let over = px >= dx && px <= dx + dw && py >= dy && py <= dy + dh;
        if !over || self.max_scroll <= 0.0 {
            return false;
        }
        let step = config.icon_size_px + 8.0;
        let next = (self.scroll_offset - delta_y * step).clamp(0.0, self.max_scroll);
        let moved = (next - self.scroll_offset).abs() > 0.1;
        self.scroll_offset = next;
        moved
    }

    /// Handles left-click on the Launcher button or any Dock app icon.
    #[must_use]
    pub fn handle_left_click(&self, px: f32, py: f32) -> Option<DockAction> {
        if self
            .launcher_rect
            .is_some_and(|[lx, ly, lw, lh]| px >= lx && px <= lx + lw && py >= ly && py <= ly + lh)
        {
            return Some(DockAction::ToggleLauncher);
        }
        for item in &self.items {
            let [ix, iy, iw, ih] = item.rect;
            if px >= ix && px <= ix + iw && py >= iy && py <= iy + ih {
                if let Some(&first_hwnd) = item.window_ids.first() {
                    return Some(DockAction::ActivateWindow(first_hwnd));
                }
                return Some(DockAction::LaunchPinnedApp(item.app_id.clone()));
            }
        }
        None
    }

    /// Appends the Dock's SDF `HitRect` to the liquid frame scene when visible.
    pub fn collect_liquid_rect(&self, config: &DockConfig, out: &mut Vec<HitRect>) {
        if !config.enabled || self.reveal_spring.value <= 0.03 {
            return;
        }
        let [x, y, w, h] = self.dock_rect;
        if w <= 1.0 || h <= 1.0 {
            return;
        }
        let r = if config.detached_island { 20.0 } else { 18.0 };
        out.push(HitRect {
            center_x: x + w * 0.5,
            center_y: y + h * 0.5,
            half_w: w * 0.5,
            half_h: h * 0.5,
            radii: [r; 4],
        });
    }

    /// Emits batched GPU primitives for the Launcher button, magnified app tiles, and active pips.
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &DockConfig,
        dpi_scale: f32,
    ) {
        self.emit_draw_primitives_with_sprites(
            draw, atlas, None, palette, budget, config, dpi_scale,
        );
    }

    /// Emits batched Dock primitives using native full-color Win32 RGBA app icons from `sprites`
    /// when extracted, with crisp monogram fallback.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives_with_sprites(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: Option<&SpriteAtlas>,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &DockConfig,
        dpi_scale: f32,
    ) {
        if !config.enabled || self.reveal_spring.value <= 0.03 {
            return;
        }
        let scale = dpi_scale.clamp(1.0, 4.0);
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 10.0 * scale,
        };
        let card = palette.surface_container_high.to_f32_array();
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let hairline = palette.outline_variant.to_f32_array();

        if let Some([lx, ly, lw, lh]) = self.launcher_rect {
            draw.push_rounded_rect(
                lx,
                ly,
                lw,
                lh,
                12.0 * scale,
                [card[0], card[1], card[2], 0.92],
                1.0,
                [primary[0], primary[1], primary[2], 0.55],
                shadow * 0.5,
            );
            let icon_sz = lw * 0.58;
            atlas.push_icon(
                draw,
                VectorIcon::HalcyonLogo,
                lx + (lw - icon_sz) * 0.5,
                ly + (lh - icon_sz) * 0.5,
                icon_sz,
                primary,
            );
        }

        for (idx, item) in self.items.iter().enumerate() {
            let [ix, iy, iw, ih] = item.rect;
            let hovered = self.hovered_index == Some(idx);
            let border = if item.is_focused {
                [primary[0], primary[1], primary[2], 0.85]
            } else if hovered {
                [secondary[0], secondary[1], secondary[2], 0.7]
            } else {
                [hairline[0], hairline[1], hairline[2], 0.45]
            };

            draw.push_rounded_rect(
                ix,
                iy,
                iw,
                ih,
                12.0 * scale,
                [card[0], card[1], card[2], 0.92],
                1.0,
                border,
                if hovered { shadow } else { shadow * 0.4 },
            );

            let sprite_uv = sprites.and_then(|sp| {
                item.window_ids
                    .first()
                    .and_then(|hwnd| sp.uv_for(&format!("hwnd:{hwnd}")))
                    .or_else(|| sp.uv_for(&format!("app:{}", item.app_id.to_ascii_lowercase())))
            });

            if let Some(uv) = sprite_uv {
                let pad = (iw * 0.16).max(4.0);
                draw.push_sprite_quad(
                    ix + pad,
                    iy + pad,
                    (iw - pad * 2.0).max(8.0),
                    (ih - pad * 2.0).max(8.0),
                    uv,
                    [1.0, 1.0, 1.0, 1.0],
                );
            } else {
                let initial = item
                    .label
                    .chars()
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| "A".to_string());
                let font_sz = (ih * 0.44).clamp(12.0, 28.0);
                let (tw, th) = atlas.measure_text(FontFace::DisplaySans, &initial, font_sz);
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &initial,
                    ix + (iw - tw) * 0.5,
                    iy + (ih - th) * 0.5,
                    font_sz,
                    if item.is_focused { primary } else { fg },
                );
            }

            // Running / focused / minimized indicator pip along the outer dock edge.
            if !item.window_ids.is_empty() {
                let pip_w = if item.is_focused {
                    14.0 * scale
                } else {
                    6.0 * scale
                };
                let pip_h = 3.5 * scale;
                let pip_col = if item.is_focused {
                    primary
                } else if item.all_minimized {
                    [hairline[0], hairline[1], hairline[2], 0.8]
                } else {
                    secondary
                };
                let pip_x = ix + (iw - pip_w) * 0.5;
                let pip_y = match config.edge {
                    ScreenEdge::Bottom => iy + ih + 3.0 * scale,
                    ScreenEdge::Top => iy - pip_h - 3.0 * scale,
                    ScreenEdge::Left | ScreenEdge::Right => iy + ih - pip_h - 2.0 * scale,
                };
                draw.push_rounded_rect(
                    pip_x,
                    pip_y,
                    pip_w,
                    pip_h,
                    pip_h * 0.5,
                    pip_col,
                    0.0,
                    [0.0; 4],
                    0.0,
                );
            }
        }
    }
}

/// Exact Caelestia v2 raised-cosine magnification curve (`DockWrapper.qml:546-558`).
#[must_use]
pub fn compute_raised_cosine_magnification(
    cursor_pos: f32,
    item_start: f32,
    item_end: f32,
    item_size: f32,
    spacing: f32,
    max_magnification: f32,
) -> f32 {
    if max_magnification <= 1.001 {
        return 1.0;
    }
    let dist = if cursor_pos < item_start {
        item_start - cursor_pos
    } else if cursor_pos > item_end {
        cursor_pos - item_end
    } else {
        0.0
    };

    let reach = ((item_size + spacing) * 2.2).max(1.0);
    if dist >= reach {
        return 1.0;
    }
    let factor = 0.5 * (1.0 + ((dist / reach) * PI).cos());
    1.0 + (max_magnification - 1.0) * factor
}

fn compute_dodge_rect(screen_w: f32, screen_h: f32, edge: ScreenEdge, depth: f32) -> [i32; 4] {
    let w = screen_w.round() as i32;
    let h = screen_h.round() as i32;
    let d = depth.round() as i32;
    match edge {
        ScreenEdge::Bottom => [0, h - d, w, h],
        ScreenEdge::Top => [0, 0, w, d],
        ScreenEdge::Left => [0, 0, d, h],
        ScreenEdge::Right => [w - d, 0, w, h],
    }
}

fn rects_overlap(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

fn display_name_for_app(slug: &str) -> String {
    let cleaned = slug.trim_end_matches(".exe").replace(['-', '_'], " ");
    let mut chars = cleaned.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => "App".to_string(),
    }
}
