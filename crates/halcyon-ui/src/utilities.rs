//! Bottom-Right Extruding Morphing Utilities Drawer (`Win+A`, `Operate` Surface Archetype).
//!
//! Unites:
//! - Interactive Master Volume & Display Brightness sliders
//! - 2×5 Quick Toggles grid (Wi-Fi, Bluetooth, Mic Mute, Gaming Mode, Night Light, Keep Awake,
//!   Focus/DND, Auto-Tiling, Dark Mode, Desktop Icons)
//! - Pomodoro & Countdown Timers strip (live tabular `MM:SS`)
//! - Screen Recorder controls (`30 / 60 FPS` + live elapsed recording indicator)
//! - LAN Nearby Quick Share (visibility toggle, LAN peers, 1-click clipboard beam, and
//!   explicit Accept / Decline consent card for incoming transfers).

use halcyon_config::{UtilitiesConfig, WindowLayoutMode};
use halcyon_gpu::{EffectiveRenderMode, RenderBudget, ShadowQuality};
use halcyon_services::{
    IncomingShareOffer, QuickSharePeer, QuickShareTransferStatus, TimerPresetKind, TimersController,
};
use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;

/// Interactive action emitted when clicking or adjusting controls inside the Utilities Drawer.
#[derive(Debug, Clone, PartialEq)]
pub enum UtilitiesAction {
    SetVolume(f32),
    ToggleVolumeMute,
    SetBrightness(f32),
    QuickToggle(String),
    TimerSelectPreset(TimerPresetKind),
    TimerToggleStartPause,
    TimerReset,
    TimerAdjustSecs(i32),
    ToggleScreenRecord,
    CycleRecorderFps,
    ToggleQuickShare,
    QuickShareSendClipboard(QuickSharePeer),
    QuickShareRespond { offer_id: u64, accept: bool },
    CloseUtilities,
}

/// Live system & service state rendered inside the Utilities Drawer each frame.
pub struct UtilitiesDataContext<'a> {
    pub volume: f32,
    pub volume_muted: bool,
    pub mic_muted: bool,
    pub brightness: f32,
    pub gaming_mode: bool,
    pub keep_awake: bool,
    pub dnd_active: bool,
    pub dark_mode: bool,
    pub desktop_icons_visible: bool,
    pub layout_mode: WindowLayoutMode,
    pub gpu_mode: EffectiveRenderMode,
    pub timer_label: &'a str,
    pub timer_remaining_secs: u32,
    pub timer_running: bool,
    pub timer_progress: f32,
    pub recording_active: bool,
    pub recording_elapsed_secs: u32,
    pub recorder_fps: u32,
    pub quick_share_enabled: bool,
    pub quick_share_device_name: &'a str,
    pub quick_share_peers: &'a [QuickSharePeer],
    pub quick_share_offers: &'a [IncomingShareOffer],
    pub quick_share_transfers: &'a [QuickShareTransferStatus],
}

#[derive(Debug, Clone)]
struct UtilClickRegion {
    rect: [f32; 4],
    action: UtilitiesAction,
}

/// Stateful Bottom-Right Morphing Utilities Drawer (`Win+A`).
pub struct UtilitiesState {
    pub open: bool,
    pub open_spring: Spring1D,
    pub drawer_rect: [f32; 4],
    volume_bar_rect: [f32; 4],
    brightness_bar_rect: [f32; 4],
    click_regions: Vec<UtilClickRegion>,
}

impl Default for UtilitiesState {
    fn default() -> Self {
        Self::new()
    }
}

impl UtilitiesState {
    /// Creates a closed Utilities Drawer with spring physics.
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: false,
            open_spring: Spring1D::new(0.0, 270.0, 27.0),
            drawer_rect: [0.0; 4],
            volume_bar_rect: [0.0; 4],
            brightness_bar_rect: [0.0; 4],
            click_regions: Vec::new(),
        }
    }

    /// Returns whether the Utilities Drawer is logically open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Returns `true` while Utilities is visible or animating out.
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.open || self.open_spring.value > 0.02
    }

    /// Toggles drawer open/closed.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.open_spring.set_target(1.0);
        }
    }

    /// Smoothly closes the Utilities Drawer.
    pub fn close(&mut self) {
        self.open = false;
        self.open_spring.set_target(0.0);
    }

    /// Steps reveal spring and updates drawer bounds anchored at bottom-right.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_secs: f32,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        frame_border_px: f32,
        right_inset: f32,
        bottom_inset: f32,
    ) -> bool {
        let moving = self.open_spring.step(dt_secs);
        let scale = dpi_scale.clamp(1.0, 4.0);
        let p = self.open_spring.value.clamp(0.0, 1.0);

        let w = (388.0 * scale).min(screen_w - 32.0 * scale);
        let h = (552.0 * scale).min(screen_h - frame_border_px * 2.0 * scale - 32.0 * scale);
        let x = screen_w - right_inset - w - 10.0 * scale;
        let target_y = screen_h - bottom_inset - h - 10.0 * scale;
        let y = target_y + (1.0 - p) * (h + 24.0 * scale);
        self.drawer_rect = [x, y, w, h];
        moving
    }

    /// Handles scroll-wheel over Volume / Brightness sliders for fine 5% adjustments.
    pub fn handle_wheel(
        &self,
        px: f32,
        py: f32,
        delta_y: f32,
        cur_vol: f32,
        cur_bri: f32,
    ) -> Option<UtilitiesAction> {
        if !self.open {
            return None;
        }
        let step = if delta_y > 0.0 { 0.05 } else { -0.05 };
        if rect_contains(self.volume_bar_rect, px, py) {
            return Some(UtilitiesAction::SetVolume((cur_vol + step).clamp(0.0, 1.0)));
        }
        if rect_contains(self.brightness_bar_rect, px, py) {
            return Some(UtilitiesAction::SetBrightness(
                (cur_bri + step).clamp(0.05, 1.0),
            ));
        }
        None
    }

    /// Handles left-clicks on sliders, Quick Toggles, Timers, Screen Recorder, and Quick Share.
    pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<UtilitiesAction> {
        if !self.open {
            return None;
        }
        if !rect_contains(self.drawer_rect, px, py) {
            self.close();
            return Some(UtilitiesAction::CloseUtilities);
        }

        if rect_contains(self.volume_bar_rect, px, py) && self.volume_bar_rect[2] > 1.0 {
            let ratio = ((px - self.volume_bar_rect[0]) / self.volume_bar_rect[2]).clamp(0.0, 1.0);
            return Some(UtilitiesAction::SetVolume(ratio));
        }
        if rect_contains(self.brightness_bar_rect, px, py) && self.brightness_bar_rect[2] > 1.0 {
            let ratio =
                ((px - self.brightness_bar_rect[0]) / self.brightness_bar_rect[2]).clamp(0.05, 1.0);
            return Some(UtilitiesAction::SetBrightness(ratio));
        }

        for reg in &self.click_regions {
            if rect_contains(reg.rect, px, py) {
                return Some(reg.action.clone());
            }
        }
        None
    }

    /// Registers the Utilities Drawer container into the GPU Liquid Quartz SDF & hit scene.
    pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>) {
        if !self.is_rendered() {
            return;
        }
        let [x, y, w, h] = self.drawer_rect;
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let r = 20.0 * dpi_scale.clamp(1.0, 4.0);
        out.push(HitRect {
            center_x: x + w * 0.5,
            center_y: y + h * 0.5,
            half_w: w * 0.5,
            half_h: h * 0.5,
            radii: [r; 4],
        });
    }

    /// Emits batched GPU primitives for sliders, 2×5 Quick Toggles, Timers, Recorder, and Quick Share.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &UtilitiesConfig,
        data: &UtilitiesDataContext<'_>,
        dpi_scale: f32,
    ) {
        if !self.is_rendered() || !config.enabled {
            return;
        }
        let scale = dpi_scale.clamp(1.0, 4.0);
        let alpha = self.open_spring.value.clamp(0.0, 1.0);
        let [dx, dy, dw, _dh] = self.drawer_rect;
        let pad = 16.0 * scale;
        let inner_w = (dw - pad * 2.0).max(160.0);

        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let card_bg = palette.surface_container_high.to_f32_array();
        let card_low = palette.surface_container_low.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let on_primary = palette.on_primary.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();
        let error_col = palette.error.to_f32_array();
        let _shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 10.0 * scale,
        };

        self.click_regions.clear();
        let mut cy = dy + pad;

        // Header
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Quick Utilities",
            dx + pad,
            cy,
            13.5 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );
        let gpu_tag = format!("{:?}", data.gpu_mode);
        let (gw, _) = atlas.measure_text(FontFace::MonoTabular, &gpu_tag, 10.5 * scale);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &gpu_tag,
            dx + dw - pad - gw,
            cy + 2.0 * scale,
            10.5 * scale,
            [secondary[0], secondary[1], secondary[2], alpha],
        );
        cy += 26.0 * scale;

        // 1. Master Volume Slider
        let mute_btn = [dx + pad, cy, 26.0 * scale, 22.0 * scale];
        self.click_regions.push(UtilClickRegion {
            rect: mute_btn,
            action: UtilitiesAction::ToggleVolumeMute,
        });
        atlas.push_icon(
            draw,
            if data.volume_muted {
                VectorIcon::VolumeMuted
            } else {
                VectorIcon::VolumeHigh
            },
            mute_btn[0] + 4.0 * scale,
            mute_btn[1] + 3.0 * scale,
            16.0 * scale,
            [primary[0], primary[1], primary[2], alpha],
        );
        let bar_x = dx + pad + 32.0 * scale;
        let bar_w = inner_w - 78.0 * scale;
        self.volume_bar_rect = [bar_x, cy + 5.0 * scale, bar_w, 12.0 * scale];
        draw.push_progress_bar(
            bar_x,
            cy + 5.0 * scale,
            bar_w,
            12.0 * scale,
            if data.volume_muted { 0.0 } else { data.volume },
            false,
            [card_low[0], card_low[1], card_low[2], 0.90 * alpha],
            [primary[0], primary[1], primary[2], 0.92 * alpha],
        );
        let vol_lbl = format!("{:3.0}%", data.volume * 100.0);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &vol_lbl,
            bar_x + bar_w + 8.0 * scale,
            cy + 4.0 * scale,
            11.0 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );
        cy += 28.0 * scale;

        // 2. Display Brightness Slider
        atlas.push_icon(
            draw,
            VectorIcon::Brightness,
            dx + pad + 4.0 * scale,
            cy + 3.0 * scale,
            16.0 * scale,
            [secondary[0], secondary[1], secondary[2], alpha],
        );
        self.brightness_bar_rect = [bar_x, cy + 5.0 * scale, bar_w, 12.0 * scale];
        draw.push_progress_bar(
            bar_x,
            cy + 5.0 * scale,
            bar_w,
            12.0 * scale,
            data.brightness,
            false,
            [card_low[0], card_low[1], card_low[2], 0.90 * alpha],
            [secondary[0], secondary[1], secondary[2], 0.92 * alpha],
        );
        let bri_lbl = format!("{:3.0}%", data.brightness * 100.0);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &bri_lbl,
            bar_x + bar_w + 8.0 * scale,
            cy + 4.0 * scale,
            11.0 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );
        cy += 34.0 * scale;

        // 3. 2×5 Quick Toggles Pill Grid
        let toggles: [(&str, &str, VectorIcon, bool); 10] = [
            ("wifi", "Wi-Fi", VectorIcon::Wifi, true),
            ("bluetooth", "Bluetooth", VectorIcon::Bluetooth, true),
            (
                "mic",
                if data.mic_muted {
                    "Mic Muted"
                } else {
                    "Mic Live"
                },
                VectorIcon::Microphone,
                !data.mic_muted,
            ),
            ("gaming", "Gaming", VectorIcon::Gpu, data.gaming_mode),
            ("nightlight", "Night", VectorIcon::NightLight, false),
            (
                "keepawake",
                "Awake",
                VectorIcon::KeepAwakeCup,
                data.keep_awake,
            ),
            ("dnd", "Focus DND", VectorIcon::BellDnd, data.dnd_active),
            (
                "tiling",
                if data.layout_mode == WindowLayoutMode::Floating {
                    "Float"
                } else {
                    "Tiling"
                },
                if data.layout_mode == WindowLayoutMode::Floating {
                    VectorIcon::LayoutFloating
                } else {
                    VectorIcon::LayoutTiling
                },
                data.layout_mode != WindowLayoutMode::Floating,
            ),
            (
                "darkmode",
                if data.dark_mode { "Dark" } else { "Light" },
                VectorIcon::Palette,
                data.dark_mode,
            ),
            (
                "desktopicons",
                "Icons",
                VectorIcon::DesktopIcons,
                data.desktop_icons_visible,
            ),
        ];

        let cols = 2usize;
        let gap = 7.0 * scale;
        let tile_w = (inner_w - gap) / cols as f32;
        let tile_h = 34.0 * scale;
        for (idx, (slug, label, icon, active)) in toggles.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let tx = dx + pad + col as f32 * (tile_w + gap);
            let ty = cy + row as f32 * (tile_h + gap);
            let rect = [tx, ty, tile_w, tile_h];
            self.click_regions.push(UtilClickRegion {
                rect,
                action: UtilitiesAction::QuickToggle((*slug).to_string()),
            });
            draw.push_rounded_rect(
                tx,
                ty,
                tile_w,
                tile_h,
                10.0 * scale,
                if *active {
                    [primary[0], primary[1], primary[2], 0.88 * alpha]
                } else {
                    [card_bg[0], card_bg[1], card_bg[2], 0.82 * alpha]
                },
                1.0,
                [outline[0], outline[1], outline[2], 0.30 * alpha],
                0.0,
            );
            let tcol = if *active { on_primary } else { fg };
            atlas.push_icon(
                draw,
                *icon,
                tx + 10.0 * scale,
                ty + 9.0 * scale,
                15.0 * scale,
                [tcol[0], tcol[1], tcol[2], alpha],
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                label,
                tx + 31.0 * scale,
                ty + 10.0 * scale,
                11.0 * scale,
                [tcol[0], tcol[1], tcol[2], alpha],
            );
        }
        cy += 5.0 * (tile_h + gap) + 6.0 * scale;

        // 4. Pomodoro & Countdown Timers Strip
        let timer_h = 68.0 * scale;
        draw.push_rounded_rect(
            dx + pad,
            cy,
            inner_w,
            timer_h,
            12.0 * scale,
            [card_low[0], card_low[1], card_low[2], 0.86 * alpha],
            1.0,
            [outline[0], outline[1], outline[2], 0.32 * alpha],
            0.0,
        );
        atlas.push_icon(
            draw,
            VectorIcon::TimerClock,
            dx + pad + 10.0 * scale,
            cy + 10.0 * scale,
            14.0 * scale,
            [primary[0], primary[1], primary[2], alpha],
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            data.timer_label,
            dx + pad + 28.0 * scale,
            cy + 10.0 * scale,
            11.0 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );
        let clock_str = TimersController::format_mm_ss(data.timer_remaining_secs);
        let (cw, _) = atlas.measure_text(FontFace::MonoTabular, &clock_str, 15.0 * scale);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &clock_str,
            dx + pad + inner_w - cw - 12.0 * scale,
            cy + 8.0 * scale,
            15.0 * scale,
            [primary[0], primary[1], primary[2], alpha],
        );
        draw.push_progress_bar(
            dx + pad + 10.0 * scale,
            cy + 30.0 * scale,
            inner_w - 20.0 * scale,
            4.0 * scale,
            data.timer_progress,
            false,
            [card_bg[0], card_bg[1], card_bg[2], 0.8 * alpha],
            [primary[0], primary[1], primary[2], 0.9 * alpha],
        );

        let tbtn_y = cy + 39.0 * scale;
        let tbtn_h = 22.0 * scale;
        let start_rect = [dx + pad + 10.0 * scale, tbtn_y, 64.0 * scale, tbtn_h];
        self.click_regions.push(UtilClickRegion {
            rect: start_rect,
            action: UtilitiesAction::TimerToggleStartPause,
        });
        draw.push_rounded_rect(
            start_rect[0],
            start_rect[1],
            start_rect[2],
            start_rect[3],
            7.0 * scale,
            [primary[0], primary[1], primary[2], 0.88 * alpha],
            0.0,
            [0.0; 4],
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            if data.timer_running { "Pause" } else { "Start" },
            start_rect[0] + 14.0 * scale,
            start_rect[1] + 4.0 * scale,
            10.5 * scale,
            [on_primary[0], on_primary[1], on_primary[2], alpha],
        );

        let reset_rect = [dx + pad + 80.0 * scale, tbtn_y, 50.0 * scale, tbtn_h];
        self.click_regions.push(UtilClickRegion {
            rect: reset_rect,
            action: UtilitiesAction::TimerReset,
        });
        draw.push_rounded_rect(
            reset_rect[0],
            reset_rect[1],
            reset_rect[2],
            reset_rect[3],
            7.0 * scale,
            [card_bg[0], card_bg[1], card_bg[2], 0.9 * alpha],
            0.0,
            [0.0; 4],
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Reset",
            reset_rect[0] + 8.0 * scale,
            reset_rect[1] + 4.0 * scale,
            10.5 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );

        let mut px = dx + pad + 138.0 * scale;
        for preset in [
            TimerPresetKind::FiveMin,
            TimerPresetKind::PomodoroFocus25,
            TimerPresetKind::DeepWork45,
        ] {
            let pw = 36.0 * scale;
            let prect = [px, tbtn_y, pw, tbtn_h];
            self.click_regions.push(UtilClickRegion {
                rect: prect,
                action: UtilitiesAction::TimerSelectPreset(preset),
            });
            draw.push_rounded_rect(
                px,
                tbtn_y,
                pw,
                tbtn_h,
                7.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.82 * alpha],
                0.0,
                [0.0; 4],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                preset.label(),
                px + 7.0 * scale,
                tbtn_y + 4.0 * scale,
                10.0 * scale,
                [muted[0], muted[1], muted[2], alpha],
            );
            px += pw + 5.0 * scale;
        }
        cy += timer_h + 8.0 * scale;

        // 5. Screen Recorder Row
        let rec_h = 34.0 * scale;
        let rec_btn_w = inner_w - 68.0 * scale;
        let rec_rect = [dx + pad, cy, rec_btn_w, rec_h];
        self.click_regions.push(UtilClickRegion {
            rect: rec_rect,
            action: UtilitiesAction::ToggleScreenRecord,
        });
        draw.push_rounded_rect(
            rec_rect[0],
            rec_rect[1],
            rec_rect[2],
            rec_rect[3],
            10.0 * scale,
            if data.recording_active {
                [error_col[0], error_col[1], error_col[2], 0.85 * alpha]
            } else {
                [card_bg[0], card_bg[1], card_bg[2], 0.85 * alpha]
            },
            1.0,
            [outline[0], outline[1], outline[2], 0.30 * alpha],
            0.0,
        );
        atlas.push_icon(
            draw,
            VectorIcon::RecordDot,
            rec_rect[0] + 10.0 * scale,
            rec_rect[1] + 9.0 * scale,
            15.0 * scale,
            if data.recording_active {
                [1.0, 1.0, 1.0, alpha]
            } else {
                [error_col[0], error_col[1], error_col[2], alpha]
            },
        );
        let rec_lbl = if data.recording_active {
            format!(
                "Stop Recording  {}",
                TimersController::format_mm_ss(data.recording_elapsed_secs)
            )
        } else {
            "Record Desktop MP4".to_string()
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &rec_lbl,
            rec_rect[0] + 32.0 * scale,
            rec_rect[1] + 10.0 * scale,
            11.0 * scale,
            if data.recording_active {
                [1.0, 1.0, 1.0, alpha]
            } else {
                [fg[0], fg[1], fg[2], alpha]
            },
        );

        let fps_rect = [dx + pad + rec_btn_w + 6.0 * scale, cy, 62.0 * scale, rec_h];
        self.click_regions.push(UtilClickRegion {
            rect: fps_rect,
            action: UtilitiesAction::CycleRecorderFps,
        });
        draw.push_rounded_rect(
            fps_rect[0],
            fps_rect[1],
            fps_rect[2],
            fps_rect[3],
            10.0 * scale,
            [card_low[0], card_low[1], card_low[2], 0.85 * alpha],
            1.0,
            [outline[0], outline[1], outline[2], 0.30 * alpha],
            0.0,
        );
        let fps_str = format!("{} FPS", data.recorder_fps);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &fps_str,
            fps_rect[0] + 10.0 * scale,
            fps_rect[1] + 10.0 * scale,
            10.5 * scale,
            [secondary[0], secondary[1], secondary[2], alpha],
        );
        cy += rec_h + 8.0 * scale;

        // 6. LAN Nearby Quick Share Panel (with Consent-Gated Incoming Offer Banner)
        let qs_h = 84.0 * scale;
        draw.push_rounded_rect(
            dx + pad,
            cy,
            inner_w,
            qs_h,
            12.0 * scale,
            [card_low[0], card_low[1], card_low[2], 0.88 * alpha],
            1.0,
            if !data.quick_share_offers.is_empty() {
                [primary[0], primary[1], primary[2], 0.85 * alpha]
            } else {
                [outline[0], outline[1], outline[2], 0.32 * alpha]
            },
            0.0,
        );
        let qs_toggle_rect = [
            dx + pad + 8.0 * scale,
            cy + 8.0 * scale,
            inner_w - 16.0 * scale,
            22.0 * scale,
        ];
        self.click_regions.push(UtilClickRegion {
            rect: qs_toggle_rect,
            action: UtilitiesAction::ToggleQuickShare,
        });
        atlas.push_icon(
            draw,
            VectorIcon::ShareNearby,
            dx + pad + 10.0 * scale,
            cy + 10.0 * scale,
            15.0 * scale,
            if data.quick_share_enabled {
                [primary[0], primary[1], primary[2], alpha]
            } else {
                [muted[0], muted[1], muted[2], alpha]
            },
        );
        let qs_hdr = format!(
            "Nearby Quick Share: {} ({})",
            if data.quick_share_enabled {
                "Visible"
            } else {
                "Off"
            },
            data.quick_share_device_name
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &qs_hdr,
            dx + pad + 30.0 * scale,
            cy + 11.0 * scale,
            10.5 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );

        if let Some(offer) = data.quick_share_offers.first() {
            let line = format!(
                "{} -> {} (PIN {})",
                offer.sender_name, offer.file_name, offer.pin_code
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &line,
                dx + pad + 10.0 * scale,
                cy + 34.0 * scale,
                10.0 * scale,
                [primary[0], primary[1], primary[2], alpha],
            );
            let bw = (inner_w - 28.0 * scale) * 0.5;
            let by = cy + 54.0 * scale;
            let acc = [dx + pad + 10.0 * scale, by, bw, 22.0 * scale];
            let dec = [dx + pad + 18.0 * scale + bw, by, bw, 22.0 * scale];
            self.click_regions.push(UtilClickRegion {
                rect: acc,
                action: UtilitiesAction::QuickShareRespond {
                    offer_id: offer.offer_id,
                    accept: true,
                },
            });
            self.click_regions.push(UtilClickRegion {
                rect: dec,
                action: UtilitiesAction::QuickShareRespond {
                    offer_id: offer.offer_id,
                    accept: false,
                },
            });
            draw.push_rounded_rect(
                acc[0],
                acc[1],
                acc[2],
                acc[3],
                7.0 * scale,
                [primary[0], primary[1], primary[2], 0.9 * alpha],
                0.0,
                [0.0; 4],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Accept File",
                acc[0] + 18.0 * scale,
                acc[1] + 4.0 * scale,
                10.0 * scale,
                [on_primary[0], on_primary[1], on_primary[2], alpha],
            );
            draw.push_rounded_rect(
                dec[0],
                dec[1],
                dec[2],
                dec[3],
                7.0 * scale,
                [error_col[0], error_col[1], error_col[2], 0.25 * alpha],
                1.0,
                [error_col[0], error_col[1], error_col[2], 0.5 * alpha],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Decline",
                dec[0] + 24.0 * scale,
                dec[1] + 4.0 * scale,
                10.0 * scale,
                [error_col[0], error_col[1], error_col[2], alpha],
            );
        } else if let Some(peer) = data.quick_share_peers.first() {
            let beam_rect = [
                dx + pad + 10.0 * scale,
                cy + 38.0 * scale,
                inner_w - 20.0 * scale,
                32.0 * scale,
            ];
            self.click_regions.push(UtilClickRegion {
                rect: beam_rect,
                action: UtilitiesAction::QuickShareSendClipboard(peer.clone()),
            });
            draw.push_rounded_rect(
                beam_rect[0],
                beam_rect[1],
                beam_rect[2],
                beam_rect[3],
                9.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.88 * alpha],
                1.0,
                [primary[0], primary[1], primary[2], 0.50 * alpha],
                0.0,
            );
            let plbl = format!("Beam Clipboard -> {} ({})", peer.device_name, peer.ip);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &plbl,
                beam_rect[0] + 10.0 * scale,
                beam_rect[1] + 9.0 * scale,
                10.5 * scale,
                [fg[0], fg[1], fg[2], alpha],
            );
        } else if let Some(last) = data.quick_share_transfers.last() {
            let pct = if last.total_bytes > 0 {
                (last.bytes_transferred as f32 / last.total_bytes as f32 * 100.0).min(100.0)
            } else {
                100.0
            };
            let status = format!("Last transfer: {} ({pct:.0}%)", last.file_name);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &status,
                dx + pad + 10.0 * scale,
                cy + 42.0 * scale,
                10.0 * scale,
                [secondary[0], secondary[1], secondary[2], alpha],
            );
        } else {
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Listening on LAN UDP 48720 for Halcyon peers...",
                dx + pad + 10.0 * scale,
                cy + 42.0 * scale,
                10.0 * scale,
                [muted[0], muted[1], muted[2], alpha],
            );
        }
    }
}

fn rect_contains(rect: [f32; 4], px: f32, py: f32) -> bool {
    px >= rect[0] && px <= rect[0] + rect[2] && py >= rect[1] && py <= rect[1] + rect[3]
}
