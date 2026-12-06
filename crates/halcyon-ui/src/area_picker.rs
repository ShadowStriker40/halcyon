//! Interactive Region Screen Capture, Native Windows OCR, Visual Lens & Magnifier Color Picker
//! (`#![deny(unsafe_code)]`), inspired by Caelestia's `areapicker/Picker.qml`.
//!
//! Features hover-to-window auto-snapping (`Spring1D`), drag rubberband with tabular `W × H`
//! readout, top floating mode-switcher toolbar (`1..4`, `Esc`), and a live 120fps Color Picker
//! magnifier loupe showing `#HEX`, `rgb(...)`, and `oklch(...)` values.

use serde::{Deserialize, Serialize};

use halcyon_theme::{HalcyonPalette, Rgba8};

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Active capture/inspection tool inside the Area Picker overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AreaPickerMode {
    Screenshot,
    OcrCapture,
    VisualLens,
    ColorPicker,
}

impl AreaPickerMode {
    /// Ordered modes displayed on the top floating Area Picker toolbar.
    pub const ALL: &'static [Self] = &[
        Self::Screenshot,
        Self::OcrCapture,
        Self::VisualLens,
        Self::ColorPicker,
    ];

    /// Short concise toolbar label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Screenshot => "Capture",
            Self::OcrCapture => "OCR Text",
            Self::VisualLens => "Visual Lens",
            Self::ColorPicker => "Color Picker",
        }
    }

    /// Uniform-stroke geometric icon for this capture tool.
    #[must_use]
    pub const fn icon(self) -> VectorIcon {
        match self {
            Self::Screenshot => VectorIcon::ScreenCapture,
            Self::OcrCapture => VectorIcon::OcrText,
            Self::VisualLens => VectorIcon::VisualLens,
            Self::ColorPicker => VectorIcon::Eyedropper,
        }
    }
}

/// Action emitted by `AreaPickerState` when the user commits a region, picks a color, or cancels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AreaPickerAction {
    CommitRegion {
        mode: AreaPickerMode,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    },
    CommitColor {
        rgba: Rgba8,
        hex: String,
        rgb_text: String,
        oklch_text: String,
        copy_oklch: bool,
    },
    SwitchMode(AreaPickerMode),
    Cancel,
}

/// Interactive state machine for the fullscreen Region Capture / OCR / Visual Lens / Color Picker overlay.
#[derive(Debug, Clone)]
pub struct AreaPickerState {
    pub open: bool,
    pub mode: AreaPickerMode,
    pub dragging: bool,
    pub on_window_snap: bool,
    pub cursor_x: f32,
    pub cursor_y: f32,
    drag_anchor: (f32, f32),
    target_rect: [f32; 4],
    pub sel_x: Spring1D,
    pub sel_y: Spring1D,
    pub sel_w: Spring1D,
    pub sel_h: Spring1D,
    pub open_spring: Spring1D,
    pub hovered_color: Rgba8,
    window_rects: Vec<[f32; 4]>,
    toolbar_hits: Vec<(AreaPickerMode, [f32; 4])>,
    close_btn_rect: [f32; 4],
}

impl Default for AreaPickerState {
    fn default() -> Self {
        Self::new()
    }
}

impl AreaPickerState {
    /// Creates a closed `AreaPickerState`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: false,
            mode: AreaPickerMode::Screenshot,
            dragging: false,
            on_window_snap: false,
            cursor_x: 960.0,
            cursor_y: 540.0,
            drag_anchor: (0.0, 0.0),
            target_rect: [760.0, 420.0, 400.0, 240.0],
            sel_x: Spring1D::new(760.0, 380.0, 32.0),
            sel_y: Spring1D::new(420.0, 380.0, 32.0),
            sel_w: Spring1D::new(400.0, 380.0, 32.0),
            sel_h: Spring1D::new(240.0, 380.0, 32.0),
            open_spring: Spring1D::new(0.0, 360.0, 30.0),
            hovered_color: Rgba8::rgb(124, 196, 250),
            window_rects: Vec::new(),
            toolbar_hits: Vec::new(),
            close_btn_rect: [0.0; 4],
        }
    }

    /// Returns `true` while the Area Picker overlay is active.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Returns `true` while active or still fading out.
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.open || self.open_spring.value > 0.01
    }

    /// Opens the Area Picker in `mode` with current visible monitor-local window rects for auto-snapping.
    pub fn open_mode(
        &mut self,
        mode: AreaPickerMode,
        screen_w: f32,
        screen_h: f32,
        client_rects: Vec<[f32; 4]>,
    ) {
        self.open = true;
        self.mode = mode;
        self.dragging = false;
        self.window_rects = client_rects;
        self.open_spring.set_target(1.0);

        let initial = self.window_rects.first().copied().unwrap_or([
            screen_w * 0.5 - 220.0,
            screen_h * 0.5 - 140.0,
            440.0,
            280.0,
        ]);
        self.on_window_snap = !self.window_rects.is_empty();
        self.set_selection_immediate(initial);
    }

    /// Closes the Area Picker cleanly.
    pub fn close(&mut self) {
        self.open = false;
        self.dragging = false;
        self.open_spring.set_target(0.0);
    }

    fn set_selection_immediate(&mut self, r: [f32; 4]) {
        self.target_rect = r;
        self.sel_x.value = r[0];
        self.sel_x.target = r[0];
        self.sel_y.value = r[1];
        self.sel_y.target = r[1];
        self.sel_w.value = r[2];
        self.sel_w.target = r[2];
        self.sel_h.value = r[3];
        self.sel_h.target = r[3];
    }

    fn set_selection_target(&mut self, r: [f32; 4]) {
        self.target_rect = r;
        self.sel_x.set_target(r[0]);
        self.sel_y.set_target(r[1]);
        self.sel_w.set_target(r[2]);
        self.sel_h.set_target(r[3]);
    }

    /// Updates the hovered pixel color sampled by `halcyon-shell` from the frozen monitor frame.
    pub fn set_hovered_color(&mut self, color: Rgba8) {
        self.hovered_color = color;
    }

    /// Formats the active hovered pixel into `(#HEX, rgb(...), oklch(...))`.
    #[must_use]
    pub fn format_color_strings(color: Rgba8) -> (String, String, String) {
        let hex = color.to_hex();
        let rgb = format!("rgb({}, {}, {})", color.r, color.g, color.b);
        let oklch = color.to_oklch();
        let oklch_str = format!(
            "oklch({:.1}% {:.3} {:.1})",
            oklch.l * 100.0,
            oklch.c,
            oklch.h
        );
        (hex, rgb, oklch_str)
    }

    /// Steps selection snapping & reveal springs.
    pub fn tick(&mut self, dt_secs: f32, screen_w: f32, dpi_scale: f32) -> bool {
        let dt = dt_secs.clamp(0.0, 0.05);
        let mut anim = self.open_spring.step(dt);
        if self.dragging {
            self.set_selection_immediate(self.target_rect);
        } else {
            anim |= self.sel_x.step(dt);
            anim |= self.sel_y.step(dt);
            anim |= self.sel_w.step(dt);
            anim |= self.sel_h.step(dt);
        }

        // Compute top floating toolbar button rects cleanly every tick.
        let s = dpi_scale.clamp(1.0, 4.0);
        let bar_h = 44.0 * s;
        let btn_w = 114.0 * s;
        let close_w = 36.0 * s;
        let gap = 6.0 * s;
        let pad = 8.0 * s;
        let total_w = pad * 2.0 + btn_w * 4.0 + close_w + gap * 4.0;
        let bx = (screen_w - total_w) * 0.5;
        let by = 24.0 * s;

        self.toolbar_hits.clear();
        let mut cx = bx + pad;
        for &m in AreaPickerMode::ALL {
            self.toolbar_hits
                .push((m, [cx, by + 5.0 * s, btn_w, bar_h - 10.0 * s]));
            cx += btn_w + gap;
        }
        self.close_btn_rect = [cx, by + 5.0 * s, close_w, bar_h - 10.0 * s];
        anim
    }

    /// Handles `Escape` (cancel), `1..=4` (mode switch), and `Enter` (confirm snapped region).
    pub fn handle_key_down(&mut self, vk: u16, shift: bool) -> Option<AreaPickerAction> {
        if !self.open {
            return None;
        }
        match vk {
            0x1B => {
                self.close();
                Some(AreaPickerAction::Cancel)
            }
            0x31 => {
                self.mode = AreaPickerMode::Screenshot;
                Some(AreaPickerAction::SwitchMode(self.mode))
            }
            0x32 => {
                self.mode = AreaPickerMode::OcrCapture;
                Some(AreaPickerAction::SwitchMode(self.mode))
            }
            0x33 => {
                self.mode = AreaPickerMode::VisualLens;
                Some(AreaPickerAction::SwitchMode(self.mode))
            }
            0x34 => {
                self.mode = AreaPickerMode::ColorPicker;
                Some(AreaPickerAction::SwitchMode(self.mode))
            }
            0x0D => {
                if self.mode == AreaPickerMode::ColorPicker {
                    let (hex, rgb_text, oklch_text) =
                        Self::format_color_strings(self.hovered_color);
                    let rgba = self.hovered_color;
                    self.close();
                    Some(AreaPickerAction::CommitColor {
                        rgba,
                        hex,
                        rgb_text,
                        oklch_text,
                        copy_oklch: shift,
                    })
                } else {
                    self.commit_current_region()
                }
            }
            _ => None,
        }
    }

    /// Updates cursor coordinates, rubberband selection while dragging, or window auto-snap while hovering.
    pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool {
        if !self.open {
            return false;
        }
        self.cursor_x = px;
        self.cursor_y = py;

        if self.mode == AreaPickerMode::ColorPicker {
            return true;
        }

        if self.dragging {
            self.on_window_snap = false;
            let x0 = self.drag_anchor.0.min(px);
            let y0 = self.drag_anchor.1.min(py);
            let w = (px - self.drag_anchor.0).abs().max(2.0);
            let h = (py - self.drag_anchor.1).abs().max(2.0);
            self.set_selection_immediate([x0, y0, w, h]);
            return true;
        }

        for &r in &self.window_rects {
            if point_in_rect(px, py, r) {
                self.on_window_snap = true;
                self.set_selection_target(r);
                return true;
            }
        }
        false
    }

    /// Handles left-button press: toolbar mode switch, Color Picker pick, or drag anchor start.
    pub fn handle_pointer_down(
        &mut self,
        px: f32,
        py: f32,
        shift: bool,
    ) -> Option<AreaPickerAction> {
        if !self.open {
            return None;
        }
        self.cursor_x = px;
        self.cursor_y = py;

        if point_in_rect(px, py, self.close_btn_rect) {
            self.close();
            return Some(AreaPickerAction::Cancel);
        }
        for &(m, rect) in &self.toolbar_hits {
            if point_in_rect(px, py, rect) {
                self.mode = m;
                self.dragging = false;
                return Some(AreaPickerAction::SwitchMode(m));
            }
        }

        if self.mode == AreaPickerMode::ColorPicker {
            let (hex, rgb_text, oklch_text) = Self::format_color_strings(self.hovered_color);
            let rgba = self.hovered_color;
            self.close();
            return Some(AreaPickerAction::CommitColor {
                rgba,
                hex,
                rgb_text,
                oklch_text,
                copy_oklch: shift,
            });
        }

        self.dragging = true;
        self.drag_anchor = (px, py);
        None
    }

    /// Completes region selection on mouse release (preserving window snap if the user clicked without dragging).
    pub fn handle_pointer_up(&mut self, px: f32, py: f32) -> Option<AreaPickerAction> {
        if !self.open || !self.dragging {
            return None;
        }
        self.dragging = false;
        let dx = (px - self.drag_anchor.0).abs();
        let dy = (py - self.drag_anchor.1).abs();
        if dx >= 8.0 && dy >= 8.0 {
            let x0 = self.drag_anchor.0.min(px);
            let y0 = self.drag_anchor.1.min(py);
            self.set_selection_immediate([x0, y0, dx, dy]);
        }
        self.commit_current_region()
    }

    fn commit_current_region(&mut self) -> Option<AreaPickerAction> {
        let x = self.target_rect[0].max(0.0).round() as u32;
        let y = self.target_rect[1].max(0.0).round() as u32;
        let w = self.target_rect[2].max(4.0).round() as u32;
        let h = self.target_rect[3].max(4.0).round() as u32;
        let mode = self.mode;
        self.close();
        Some(AreaPickerAction::CommitRegion { mode, x, y, w, h })
    }

    /// Registers a full-screen hit rect while open so all clicks/drags route cleanly to Area Picker.
    pub fn collect_hit_rect(&self, screen_w: f32, screen_h: f32, out: &mut Vec<HitRect>) {
        if !self.open {
            return;
        }
        out.push(HitRect {
            center_x: screen_w * 0.5,
            center_y: screen_h * 0.5,
            half_w: screen_w * 0.5,
            half_h: screen_h * 0.5,
            radii: [0.0; 4],
        });
    }

    /// Emits selection veil, snapped/dragged region frame, dimension readout, toolbar pill,
    /// and live Color Picker Magnifier Loupe (`"picker:loupe"` in `SpriteAtlas`).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
    ) {
        if !self.is_rendered() {
            return;
        }
        let s = dpi_scale.clamp(1.0, 4.0);
        let alpha = self.open_spring.value.clamp(0.0, 1.0);
        let veil_col = [0.03, 0.05, 0.09, 0.42 * alpha];

        if self.mode != AreaPickerMode::ColorPicker {
            let rx = self.sel_x.value.clamp(0.0, screen_w);
            let ry = self.sel_y.value.clamp(0.0, screen_h);
            let rw = self.sel_w.value.clamp(2.0, screen_w - rx);
            let rh = self.sel_h.value.clamp(2.0, screen_h - ry);

            // 4 surrounding dimmed veil rects leaving the selected region crystal clear.
            draw.push_rounded_rect(0.0, 0.0, screen_w, ry, 0.0, veil_col, 0.0, [0.0; 4], 0.0);
            draw.push_rounded_rect(
                0.0,
                ry + rh,
                screen_w,
                (screen_h - (ry + rh)).max(0.0),
                0.0,
                veil_col,
                0.0,
                [0.0; 4],
                0.0,
            );
            draw.push_rounded_rect(0.0, ry, rx, rh, 0.0, veil_col, 0.0, [0.0; 4], 0.0);
            draw.push_rounded_rect(
                rx + rw,
                ry,
                (screen_w - (rx + rw)).max(0.0),
                rh,
                0.0,
                veil_col,
                0.0,
                [0.0; 4],
                0.0,
            );

            // Crisp selection outline + corner accent ticks.
            let mut border_col = palette.primary.to_f32_array();
            border_col[3] = alpha;
            let rounding = if self.on_window_snap {
                10.0 * s
            } else {
                2.0 * s
            };
            draw.push_rounded_rect(
                rx,
                ry,
                rw,
                rh,
                rounding,
                [0.0, 0.0, 0.0, 0.004],
                2.0 * s,
                border_col,
                0.0,
            );

            // Tabular dimension badge (`W x H`).
            let dim_label = format!("{} x {}", rw.round() as u32, rh.round() as u32);
            let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &dim_label, 12.0 * s);
            let bw = tw + 18.0 * s;
            let bh = 24.0 * s;
            let bx = rx.clamp(12.0 * s, (screen_w - bw - 12.0 * s).max(12.0 * s));
            let by = if ry > bh + 10.0 * s {
                ry - bh - 8.0 * s
            } else {
                ry + 8.0 * s
            };
            let mut badge_bg = palette.surface_container_high.to_f32_array();
            badge_bg[3] = 0.92 * alpha;
            draw.push_rounded_rect(bx, by, bw, bh, 8.0 * s, badge_bg, 1.0, border_col, 6.0 * s);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &dim_label,
                bx + 9.0 * s,
                by + 5.0 * s,
                12.0 * s,
                palette.on_surface.to_f32_array(),
            );
        } else {
            // Color Picker mode: subtle crosshair + live Magnifier Loupe & HEX/RGB/OKLCH readout card.
            let mut cross = palette.on_surface.to_f32_array();
            cross[3] = 0.85 * alpha;
            draw.push_rounded_rect(
                self.cursor_x - 14.0 * s,
                self.cursor_y - 1.0,
                28.0 * s,
                2.0,
                1.0,
                cross,
                0.0,
                [0.0; 4],
                0.0,
            );
            draw.push_rounded_rect(
                self.cursor_x - 1.0,
                self.cursor_y - 14.0 * s,
                2.0,
                28.0 * s,
                1.0,
                cross,
                0.0,
                [0.0; 4],
                0.0,
            );

            let card_w = 244.0 * s;
            let card_h = 138.0 * s;
            let flip_left = self.cursor_x + 28.0 * s + card_w > screen_w - 16.0 * s;
            let flip_up = self.cursor_y + 28.0 * s + card_h > screen_h - 16.0 * s;
            let cx = if flip_left {
                (self.cursor_x - card_w - 22.0 * s).max(16.0 * s)
            } else {
                self.cursor_x + 22.0 * s
            };
            let cy = if flip_up {
                (self.cursor_y - card_h - 22.0 * s).max(80.0 * s)
            } else {
                self.cursor_y + 22.0 * s
            };

            let mut card_bg = palette.surface_container_high.to_f32_array();
            card_bg[3] = 0.94 * alpha;
            let mut card_border = palette.outline_variant.to_f32_array();
            card_border[3] = 0.7 * alpha;
            draw.push_rounded_rect(
                cx,
                cy,
                card_w,
                card_h,
                16.0 * s,
                card_bg,
                1.0,
                card_border,
                14.0 * s,
            );

            let loupe_size = 92.0 * s;
            let lx = cx + 12.0 * s;
            let ly = cy + 12.0 * s;
            if let Some(uv) = sprites.uv_for("picker:loupe") {
                draw.push_sprite_quad(lx, ly, loupe_size, loupe_size, uv, [1.0, 1.0, 1.0, alpha]);
            }
            draw.push_rounded_rect(
                lx,
                ly,
                loupe_size,
                loupe_size,
                10.0 * s,
                [0.0, 0.0, 0.0, 0.002],
                1.5 * s,
                palette.primary.to_f32_array(),
                0.0,
            );

            let (hex, rgb_text, oklch_text) = Self::format_color_strings(self.hovered_color);
            let tx = lx + loupe_size + 12.0 * s;
            let mut swatch = self.hovered_color.to_f32_array();
            swatch[3] = alpha;
            draw.push_rounded_rect(
                tx,
                ly + 2.0 * s,
                22.0 * s,
                22.0 * s,
                6.0 * s,
                swatch,
                1.0,
                card_border,
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &hex,
                tx + 28.0 * s,
                ly + 5.0 * s,
                14.0 * s,
                palette.on_surface.to_f32_array(),
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &rgb_text,
                tx,
                ly + 36.0 * s,
                11.0 * s,
                palette.on_surface_variant.to_f32_array(),
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &oklch_text,
                tx,
                ly + 56.0 * s,
                10.5 * s,
                palette.primary.to_f32_array(),
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Click HEX | Shift OKLCH",
                cx + 12.0 * s,
                cy + card_h - 24.0 * s,
                11.0 * s,
                palette.on_surface_variant.to_f32_array(),
            );
        }

        // Top floating mode switcher pill.
        if let Some((_, first_r)) = self.toolbar_hits.first() {
            let bar_x = first_r[0] - 8.0 * s;
            let bar_y = first_r[1] - 5.0 * s;
            let bar_w = (self.close_btn_rect[0] + self.close_btn_rect[2] + 8.0 * s) - bar_x;
            let bar_h = first_r[3] + 10.0 * s;

            let mut tb_bg = palette.surface_container_high.to_f32_array();
            tb_bg[3] = 0.94 * alpha;
            let mut tb_border = palette.outline_variant.to_f32_array();
            tb_border[3] = 0.65 * alpha;
            draw.push_rounded_rect(
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                22.0 * s,
                tb_bg,
                1.0,
                tb_border,
                16.0 * s,
            );

            for &(m, r) in &self.toolbar_hits {
                let active = m == self.mode;
                let fill = if active {
                    palette.primary.to_f32_array()
                } else {
                    palette.surface_container.to_f32_array()
                };
                let fg = if active {
                    palette.on_primary.to_f32_array()
                } else {
                    palette.on_surface.to_f32_array()
                };
                draw.push_rounded_rect(r[0], r[1], r[2], r[3], 15.0 * s, fill, 0.0, [0.0; 4], 0.0);
                atlas.push_icon(
                    draw,
                    m.icon(),
                    r[0] + 10.0 * s,
                    r[1] + (r[3] - 15.0 * s) * 0.5,
                    15.0 * s,
                    fg,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    m.label(),
                    r[0] + 30.0 * s,
                    r[1] + (r[3] - 12.5 * s) * 0.5,
                    12.5 * s,
                    fg,
                );
            }

            let cr = self.close_btn_rect;
            draw.push_rounded_rect(
                cr[0],
                cr[1],
                cr[2],
                cr[3],
                15.0 * s,
                palette.surface_container.to_f32_array(),
                0.0,
                [0.0; 4],
                0.0,
            );
            atlas.push_icon(
                draw,
                VectorIcon::Close,
                cr[0] + (cr[2] - 14.0 * s) * 0.5,
                cr[1] + (cr[3] - 14.0 * s) * 0.5,
                14.0 * s,
                palette.on_surface.to_f32_array(),
            );
        }
    }
}

fn point_in_rect(px: f32, py: f32, r: [f32; 4]) -> bool {
    px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_theme::builtin_preset;

    #[test]
    fn area_picker_snaps_drags_switches_modes_and_formats_oklch() {
        let mut picker = AreaPickerState::new();
        picker.open_mode(
            AreaPickerMode::Screenshot,
            1920.0,
            1080.0,
            vec![[100.0, 80.0, 600.0, 400.0]],
        );
        picker.tick(0.016, 1920.0, 1.0);
        assert!(picker.is_open());

        assert!(picker.handle_pointer_move(250.0, 200.0));
        assert!(picker.on_window_snap);

        assert_eq!(
            picker.handle_key_down(0x34, false),
            Some(AreaPickerAction::SwitchMode(AreaPickerMode::ColorPicker))
        );
        picker.set_hovered_color(Rgba8::rgb(124, 196, 250));
        let (hex, rgb, oklch) = AreaPickerState::format_color_strings(picker.hovered_color);
        assert_eq!(hex, "#7CC4FA");
        assert_eq!(rgb, "rgb(124, 196, 250)");
        assert!(oklch.starts_with("oklch("));

        let palette = builtin_preset("halcyon-quartz", true);
        let mut draw = UiDrawList::with_capacity(64);
        let mut atlas = GlyphAtlas::new();
        let sprites = SpriteAtlas::new();
        picker.emit_draw_primitives(
            &mut draw, &mut atlas, &sprites, &palette, 1920.0, 1080.0, 1.0,
        );
        assert!(draw.len() > 10);
    }
}
