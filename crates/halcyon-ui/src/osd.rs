//! All 6 Volume / Brightness / Microphone / Lock-State OSD styles (`EdgeLiquid`, `Pill`,
//! `Compact`, `Radial`, `FloatingCard`, `MinimalBar`) with spring choreography, hover hold,
//! wheel scrubbing, and `liquid_frame.wgsl` border extrusion.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use halcyon_config::{OsdConfig, OsdStyle, ScreenEdge};
use halcyon_gpu::{RenderBudget, ShadowQuality};
use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;

/// Hardware or shell status channel displayed inside the Halcyon OSD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OsdChannel {
    MasterVolume,
    Microphone,
    Brightness,
    CapsLock,
    GpuMode,
    LayoutMode,
}

/// Interactive OSD feedback action triggered by scrolling or clicking the OSD slider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OsdAction {
    AdjustVolume(f32),
    ToggleVolumeMute,
    AdjustBrightness(f32),
    ToggleMicMute,
}

/// Stateful spring-animated OSD controller supporting all 6 visual styles.
#[derive(Debug, Clone)]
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

impl Default for OsdState {
    fn default() -> Self {
        Self::new()
    }
}

impl OsdState {
    /// Creates an idle hidden OSD state.
    #[must_use]
    pub fn new() -> Self {
        Self {
            channel: OsdChannel::MasterVolume,
            value: 0.5,
            muted: false,
            title: "Master Volume".to_string(),
            subtitle: "WASAPI Audio".to_string(),
            visible: false,
            hovered: false,
            reveal_spring: Spring1D::new(0.0, 320.0, 28.0),
            value_spring: Spring1D::new(0.5, 360.0, 30.0),
            osd_rect: [0.0; 4],
            hide_deadline: None,
        }
    }

    /// Triggers or refreshes the OSD with new channel values and resets the auto-hide timer.
    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        channel: OsdChannel,
        value: f32,
        muted: bool,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        config: &OsdConfig,
        now: Instant,
    ) {
        if !config.enabled {
            return;
        }
        self.channel = channel;
        self.value = value.clamp(0.0, 1.5);
        self.muted = muted;
        self.title = title.into();
        self.subtitle = subtitle.into();
        self.visible = true;
        self.reveal_spring.set_target(1.0);
        self.value_spring
            .set_target(if muted { 0.0 } else { self.value });
        self.hide_deadline =
            Some(now + Duration::from_millis(u64::from(config.hide_delay_ms.max(400))));
    }

    /// Returns `true` when the OSD is visually present on screen (including exit animation).
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.visible || self.reveal_spring.value > 0.015
    }

    /// Advances reveal/value springs, checks auto-hide expiry, and computes active layout rect.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_secs: f32,
        now: Instant,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        config: &OsdConfig,
        bar_edge: ScreenEdge,
        frame_border_px: f32,
    ) -> bool {
        if !config.enabled {
            self.visible = false;
            self.reveal_spring.set_target(0.0);
        }

        if self.visible && !self.hovered {
            if let Some(deadline) = self.hide_deadline {
                if now >= deadline {
                    self.visible = false;
                    self.hide_deadline = None;
                    self.reveal_spring.set_target(0.0);
                }
            }
        }

        let r_anim = self.reveal_spring.step(dt_secs);
        let v_anim = self.value_spring.step(dt_secs);

        let scale = dpi_scale.clamp(1.0, 4.0);
        let reveal = self.reveal_spring.value.clamp(0.0, 1.0);
        let border = frame_border_px * scale;

        self.osd_rect = match config.style {
            OsdStyle::EdgeLiquid => {
                let w = 56.0 * scale;
                let h = 224.0 * scale;
                let y = (screen_h - h) * 0.5;
                let slide = (1.0 - reveal) * (w + 10.0 * scale);
                let x = if matches!(bar_edge, ScreenEdge::Right) {
                    border - slide
                } else {
                    screen_w - border - w + slide
                };
                [x, y, w, h]
            }
            OsdStyle::Pill => {
                let w = 264.0 * scale;
                let h = 52.0 * scale;
                let x = (screen_w - w) * 0.5;
                let y = screen_h - border - 108.0 * scale + (1.0 - reveal) * 28.0 * scale;
                [x, y, w, h]
            }
            OsdStyle::Compact => {
                let w = 152.0 * scale;
                let h = 42.0 * scale;
                let x = (screen_w - w) * 0.5;
                let y = screen_h - border - 96.0 * scale + (1.0 - reveal) * 22.0 * scale;
                [x, y, w, h]
            }
            OsdStyle::Radial => {
                let size = 120.0 * scale;
                let x = (screen_w - size) * 0.5;
                let y = screen_h - border - 172.0 * scale + (1.0 - reveal) * 24.0 * scale;
                [x, y, size, size]
            }
            OsdStyle::FloatingCard => {
                let w = 304.0 * scale;
                let h = 86.0 * scale;
                let x = (screen_w - w) * 0.5;
                let y = screen_h - border - 134.0 * scale + (1.0 - reveal) * 26.0 * scale;
                [x, y, w, h]
            }
            OsdStyle::MinimalBar => {
                let w = 228.0 * scale;
                let h = 28.0 * scale;
                let x = (screen_w - w) * 0.5;
                let y = screen_h - border - 76.0 * scale + (1.0 - reveal) * 16.0 * scale;
                [x, y, w, h]
            }
        };

        r_anim || v_anim
    }

    /// Tracks pointer hover so the OSD stays open while the user scrubs it.
    pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool {
        if !self.is_rendered() {
            let was = self.hovered;
            self.hovered = false;
            return was;
        }
        let [x, y, w, h] = self.osd_rect;
        let inside = px >= x && px <= x + w && py >= y && py <= y + h;
        let changed = inside != self.hovered;
        self.hovered = inside;
        changed
    }

    /// Handles mouse wheel scrolling directly over the OSD to adjust volume or brightness.
    #[must_use]
    pub fn handle_wheel(&self, px: f32, py: f32, delta_y: f32) -> Option<OsdAction> {
        if !self.is_rendered() {
            return None;
        }
        let [x, y, w, h] = self.osd_rect;
        if px < x || px > x + w || py < y || py > y + h {
            return None;
        }
        let step = if delta_y > 0.0 { 0.05 } else { -0.05 };
        match self.channel {
            OsdChannel::MasterVolume => Some(OsdAction::AdjustVolume(step)),
            OsdChannel::Brightness => Some(OsdAction::AdjustBrightness(step)),
            _ => None,
        }
    }

    /// Handles clicking the icon inside the OSD to toggle mute when applicable.
    #[must_use]
    pub fn handle_left_click(&self, px: f32, py: f32) -> Option<OsdAction> {
        if !self.is_rendered() {
            return None;
        }
        let [x, y, w, h] = self.osd_rect;
        if px < x || px > x + w || py < y || py > y + h {
            return None;
        }
        match self.channel {
            OsdChannel::MasterVolume => Some(OsdAction::ToggleVolumeMute),
            OsdChannel::Microphone => Some(OsdAction::ToggleMicMute),
            _ => None,
        }
    }

    /// Registers the OSD surface in `liquid_frame.wgsl` + `LiquidHitScene` (`WM_NCHITTEST`).
    pub fn collect_liquid_rect(
        &self,
        config: &OsdConfig,
        bar_edge: ScreenEdge,
        dpi_scale: f32,
        out: &mut Vec<HitRect>,
    ) {
        if !self.is_rendered() {
            return;
        }
        let scale = dpi_scale.clamp(1.0, 4.0);
        let [x, y, w, h] = self.osd_rect;
        let radii = match config.style {
            OsdStyle::EdgeLiquid => {
                let r = 18.0 * scale;
                if matches!(bar_edge, ScreenEdge::Right) {
                    [r, r, 0.0, 0.0]
                } else {
                    [0.0, 0.0, r, r]
                }
            }
            OsdStyle::Pill | OsdStyle::Compact | OsdStyle::MinimalBar => {
                let r = h * 0.5;
                [r, r, r, r]
            }
            OsdStyle::Radial | OsdStyle::FloatingCard => {
                let r = 18.0 * scale;
                [r, r, r, r]
            }
        };
        out.push(HitRect {
            center_x: x + w * 0.5,
            center_y: y + h * 0.5,
            half_w: w * 0.5,
            half_h: h * 0.5,
            radii,
        });
    }

    /// Emits all instanced primitives for the selected `OsdStyle`.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &OsdConfig,
        dpi_scale: f32,
    ) {
        if !self.is_rendered() {
            return;
        }

        let scale = dpi_scale.clamp(1.0, 4.0);
        let alpha = self.reveal_spring.value.clamp(0.0, 1.0);
        let [x, y, w, h] = self.osd_rect;
        let is_over_amplified = !self.muted && self.value > 1.0;

        let accent = if self.muted {
            with_alpha(palette.error.to_f32_array(), alpha)
        } else if is_over_amplified {
            with_alpha(palette.tertiary.to_f32_array(), alpha)
        } else {
            with_alpha(palette.primary.to_f32_array(), alpha)
        };
        let track = with_alpha(
            palette.surface_container_highest.to_f32_array(),
            0.85 * alpha,
        );
        let card_bg = with_alpha(palette.surface_container_high.to_f32_array(), 0.94 * alpha);
        let border = with_alpha(palette.outline_variant.to_f32_array(), 0.85 * alpha);
        let fg = with_alpha(palette.on_surface.to_f32_array(), alpha);
        let fg_muted = with_alpha(palette.on_surface_variant.to_f32_array(), alpha);
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 10.0 * scale,
        };

        let icon = self.channel_icon();
        let readout = self.readout_label();
        let progress = if self.muted {
            0.0
        } else {
            self.value_spring.value.clamp(0.0, 1.0)
        };

        match config.style {
            OsdStyle::EdgeLiquid => {
                // Edge-extruded smoked-quartz liquid panel (background painted by liquid_frame.wgsl)
                let icon_sz = 18.0 * scale;
                atlas.push_icon(
                    draw,
                    icon,
                    x + (w - icon_sz) * 0.5,
                    y + 14.0 * scale,
                    icon_sz,
                    accent,
                );
                let track_w = 10.0 * scale;
                let track_h = h - 78.0 * scale;
                draw.push_progress_bar(
                    x + (w - track_w) * 0.5,
                    y + 42.0 * scale,
                    track_w,
                    track_h,
                    progress,
                    true,
                    track,
                    accent,
                );
                let font_px = 11.5 * scale;
                let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &readout, font_px);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &readout,
                    x + (w - tw) * 0.5,
                    y + h - 24.0 * scale,
                    font_px,
                    if self.muted { accent } else { fg },
                );
            }
            OsdStyle::Pill => {
                draw.push_rounded_rect(x, y, w, h, h * 0.5, card_bg, 1.0, border, shadow);
                let icon_sz = 18.0 * scale;
                atlas.push_icon(
                    draw,
                    icon,
                    x + 16.0 * scale,
                    y + (h - icon_sz) * 0.5,
                    icon_sz,
                    accent,
                );
                let bar_x = x + 46.0 * scale;
                let bar_w = w - 110.0 * scale;
                let bar_h = 8.0 * scale;
                draw.push_progress_bar(
                    bar_x,
                    y + (h - bar_h) * 0.5,
                    bar_w,
                    bar_h,
                    progress,
                    false,
                    track,
                    accent,
                );
                let font_px = 12.5 * scale;
                let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &readout, font_px);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &readout,
                    x + w - 16.0 * scale - tw,
                    y + (h - font_px) * 0.5,
                    font_px,
                    if self.muted { accent } else { fg },
                );
            }
            OsdStyle::Compact => {
                draw.push_rounded_rect(x, y, w, h, h * 0.5, card_bg, 1.0, border, shadow);
                let icon_sz = 16.0 * scale;
                atlas.push_icon(
                    draw,
                    icon,
                    x + 14.0 * scale,
                    y + (h - icon_sz) * 0.5 - 2.0 * scale,
                    icon_sz,
                    accent,
                );
                let font_px = 12.5 * scale;
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &readout,
                    x + 38.0 * scale,
                    y + (h - font_px) * 0.5 - 2.0 * scale,
                    font_px,
                    if self.muted { accent } else { fg },
                );
                draw.push_progress_bar(
                    x + 18.0 * scale,
                    y + h - 7.0 * scale,
                    w - 36.0 * scale,
                    3.0 * scale,
                    progress,
                    false,
                    track,
                    accent,
                );
            }
            OsdStyle::Radial => {
                // Exact 120×120 smoked-quartz card with 92px circular progress ring (6px stroke)
                draw.push_rounded_rect(x, y, w, h, 18.0 * scale, card_bg, 1.0, border, shadow);
                let ring_sz = 92.0 * scale;
                draw.push_ring_gauge(
                    x + (w - ring_sz) * 0.5,
                    y + (h - ring_sz) * 0.5,
                    ring_sz,
                    6.0 * scale,
                    progress,
                    accent,
                    track,
                );
                let icon_sz = 20.0 * scale;
                atlas.push_icon(
                    draw,
                    icon,
                    x + (w - icon_sz) * 0.5,
                    y + h * 0.5 - icon_sz - 1.0 * scale,
                    icon_sz,
                    accent,
                );
                let font_px = 12.0 * scale;
                let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &readout, font_px);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &readout,
                    x + (w - tw) * 0.5,
                    y + h * 0.5 + 6.0 * scale,
                    font_px,
                    if self.muted { accent } else { fg },
                );
            }
            OsdStyle::FloatingCard => {
                draw.push_rounded_rect(x, y, w, h, 18.0 * scale, card_bg, 1.0, border, shadow);
                let badge = 38.0 * scale;
                draw.push_rounded_rect(
                    x + 14.0 * scale,
                    y + 14.0 * scale,
                    badge,
                    badge,
                    12.0 * scale,
                    with_alpha(palette.primary_container.to_f32_array(), 0.75 * alpha),
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_icon(
                    draw,
                    icon,
                    x + 14.0 * scale + (badge - 18.0 * scale) * 0.5,
                    y + 14.0 * scale + (badge - 18.0 * scale) * 0.5,
                    18.0 * scale,
                    accent,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &self.title,
                    x + 62.0 * scale,
                    y + 14.0 * scale,
                    13.5 * scale,
                    fg,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &self.subtitle,
                    x + 62.0 * scale,
                    y + 33.0 * scale,
                    11.0 * scale,
                    fg_muted,
                );
                let font_px = 13.0 * scale;
                let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &readout, font_px);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &readout,
                    x + w - 16.0 * scale - tw,
                    y + 18.0 * scale,
                    font_px,
                    if self.muted { accent } else { fg },
                );
                draw.push_progress_bar(
                    x + 16.0 * scale,
                    y + h - 18.0 * scale,
                    w - 32.0 * scale,
                    6.0 * scale,
                    progress,
                    false,
                    track,
                    accent,
                );
            }
            OsdStyle::MinimalBar => {
                draw.push_rounded_rect(x, y, w, h, h * 0.5, card_bg, 1.0, border, shadow);
                let icon_sz = 14.0 * scale;
                atlas.push_icon(
                    draw,
                    icon,
                    x + 10.0 * scale,
                    y + (h - icon_sz) * 0.5,
                    icon_sz,
                    accent,
                );
                draw.push_progress_bar(
                    x + 30.0 * scale,
                    y + (h - 6.0 * scale) * 0.5,
                    w - 82.0 * scale,
                    6.0 * scale,
                    progress,
                    false,
                    track,
                    accent,
                );
                let font_px = 10.5 * scale;
                let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &readout, font_px);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &readout,
                    x + w - 10.0 * scale - tw,
                    y + (h - font_px) * 0.5,
                    font_px,
                    fg,
                );
            }
        }
    }

    fn channel_icon(&self) -> VectorIcon {
        match self.channel {
            OsdChannel::MasterVolume => {
                if self.muted || self.value <= 0.001 {
                    VectorIcon::VolumeMuted
                } else {
                    VectorIcon::VolumeHigh
                }
            }
            OsdChannel::Microphone => VectorIcon::Microphone,
            OsdChannel::Brightness => VectorIcon::Brightness,
            OsdChannel::CapsLock => VectorIcon::Lock,
            OsdChannel::GpuMode => VectorIcon::Gpu,
            OsdChannel::LayoutMode => VectorIcon::LayoutTiling,
        }
    }

    fn readout_label(&self) -> String {
        match self.channel {
            OsdChannel::MasterVolume | OsdChannel::Microphone => {
                if self.muted {
                    "MUTED".to_string()
                } else {
                    format!("{}%", (self.value * 100.0).round() as i32)
                }
            }
            OsdChannel::Brightness => format!("{}%", (self.value * 100.0).round() as i32),
            OsdChannel::CapsLock => {
                if self.value > 0.5 {
                    "CAPS ON".to_string()
                } else {
                    "CAPS OFF".to_string()
                }
            }
            OsdChannel::GpuMode | OsdChannel::LayoutMode => self.subtitle.clone(),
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
    use halcyon_theme::builtin_preset;

    #[test]
    fn all_six_osd_styles_render_and_auto_hide_cleanly() {
        let styles = [
            OsdStyle::EdgeLiquid,
            OsdStyle::Pill,
            OsdStyle::Compact,
            OsdStyle::Radial,
            OsdStyle::FloatingCard,
            OsdStyle::MinimalBar,
        ];
        let palette = builtin_preset("halcyon-quartz", true);
        let budget = PowerGovernor::new(Default::default(), 120).evaluate();
        let mut atlas = GlyphAtlas::new();
        let t0 = Instant::now();

        for style in styles {
            let cfg = OsdConfig {
                enabled: true,
                suppress_native_windows_osd: true,
                style,
                hide_delay_ms: 1500,
            };
            let mut osd = OsdState::new();
            osd.trigger(
                OsdChannel::MasterVolume,
                0.72,
                false,
                "Speakers",
                "WASAPI",
                &cfg,
                t0,
            );
            for step in 0..30 {
                osd.tick(
                    0.016,
                    t0 + Duration::from_millis(step * 16),
                    1920.0,
                    1080.0,
                    1.0,
                    &cfg,
                    ScreenEdge::Left,
                    8.0,
                );
            }
            assert!(osd.is_rendered());
            let mut draw = UiDrawList::with_capacity(32);
            osd.emit_draw_primitives(&mut draw, &mut atlas, &palette, &budget, &cfg, 1.0);
            assert!(
                !draw.is_empty(),
                "OSD style {style:?} produced zero primitives"
            );

            // After hide_delay_ms + spring settle, OSD must hide cleanly.
            for step in 0..80 {
                osd.tick(
                    0.02,
                    t0 + Duration::from_millis(2000 + step * 20),
                    1920.0,
                    1080.0,
                    1.0,
                    &cfg,
                    ScreenEdge::Left,
                    8.0,
                );
            }
            assert!(
                !osd.is_rendered(),
                "OSD style {style:?} failed to auto-hide"
            );
        }
    }
}
