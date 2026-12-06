//! 3-Column Frosted Windows Hello Lock Screen (`#![deny(unsafe_code)]`) inspired by Caelestia v2
//! (`Content.qml`, `Center.qml`, `Fetch.qml`, `Resources.qml`, `NotifDock.qml`).
//!
//! Layout (collapses cleanly to 1 column on portrait/narrow displays `< 1080px`):
//! - Left Column: `WeatherCard`, `HalcyonfetchCard` (OS/WM/GPU/USER/UP/BATT + 8 swatches), `MediaCard`
//! - Center Column: Large tabular `JetBrains Mono` Clock + Date, M3 Pentagon `ProfileAvatar`,
//!   Greeting Pill, and Morphing M3 **Windows Hello** Auth Pill (`Enter` / `Space` / Click)
//! - Right Column: `ResourcesCard` (CPU + Temp, RAM, Disk rings + Session Power buttons)
//!   & `NotifDock` flipping into the playable **Dino / Kurukuru Runner** (`"lockGame"` DND hold).

use chrono::Local;

use halcyon_config::LockScreenConfig;
use halcyon_gpu::PowerSource;
use halcyon_services::{
    MediaSessionSnapshot, ShellNotification, TelemetrySnapshot, WeatherForecastSnapshot,
};
use halcyon_theme::HalcyonPalette;

use crate::dino_game::DinoGameState;
use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Interactive action emitted by `LockScreenState` to `halcyon-shell`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockScreenAction {
    RequestWindowsHello,
    UnlockDirect,
    MediaPlayPause,
    MediaPrev,
    MediaNext,
    SessionSleep,
    SessionRestart,
    SessionShutdown,
}

/// Live OS & telemetry context rendered by the 3-Column Lock Screen.
pub struct LockScreenDataContext<'a> {
    pub user_name: &'a str,
    pub os_label: &'a str,
    pub wm_label: &'a str,
    pub gpu_adapter_name: &'a str,
    pub uptime_label: &'a str,
    pub power_source: PowerSource,
    pub weather: &'a WeatherForecastSnapshot,
    pub use_celsius: bool,
    pub telemetry: &'a TelemetrySnapshot,
    pub media: Option<&'a MediaSessionSnapshot>,
    pub notifications: &'a [ShellNotification],
    pub hello_available: bool,
    pub hello_verifying: bool,
    pub hello_status_label: &'a str,
}

#[derive(Debug, Clone)]
enum LockClickTarget {
    HelloUnlock,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    ToggleSessionButtons,
    SessionSleep,
    SessionRestart,
    SessionShutdown,
    ToggleRightDino,
    DinoSkin,
}

/// State machine for Halcyon's 3-Column Frosted Windows Hello Lock Screen.
#[derive(Debug, Clone)]
pub struct LockScreenState {
    pub locked: bool,
    pub frames_swapped: u32,
    pub reveal_spring: Spring1D,
    pub morph_clock: f32,
    pub show_session_controls: bool,
    pub right_shows_dino: bool,
    pub status_banner: Option<String>,
    pub dino: DinoGameState,
    click_regions: Vec<([f32; 4], LockClickTarget)>,
    dino_arena_rect: [f32; 4],
}

impl Default for LockScreenState {
    fn default() -> Self {
        Self::new()
    }
}

impl LockScreenState {
    /// Creates an unlocked `LockScreenState`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            locked: false,
            frames_swapped: 0,
            reveal_spring: Spring1D::new(0.0, 220.0, 26.0),
            morph_clock: 0.0,
            show_session_controls: false,
            right_shows_dino: false,
            status_banner: None,
            dino: DinoGameState::new(),
            click_regions: Vec::new(),
            dino_arena_rect: [0.0; 4],
        }
    }

    /// Engages the 3-Column Lock Screen (resetting Frost-Thaw reveal frames so frame 1 is blurred immediately).
    pub fn lock(&mut self) {
        if self.locked {
            return;
        }
        self.locked = true;
        self.frames_swapped = 0;
        self.reveal_spring.value = 0.0;
        self.reveal_spring.set_target(0.0);
        self.show_session_controls = false;
        self.status_banner = None;
    }

    /// Unlocks cleanly after verified Windows Hello authentication (or direct unlock when Hello is disabled).
    pub fn unlock(&mut self) {
        self.locked = false;
        self.frames_swapped = 0;
        self.reveal_spring.set_target(0.0);
        self.status_banner = None;
        self.dino.playing = false;
    }

    /// Records a frame swap while locked so Frost-Thaw reveal begins cleanly on `frames_swapped >= 2`.
    pub fn note_frame_presented(&mut self) {
        if self.locked {
            self.frames_swapped = self.frames_swapped.saturating_add(1);
            if self.frames_swapped >= 2 {
                self.reveal_spring.set_target(1.0);
            }
        }
    }

    /// Sets an ephemeral feedback message below the Windows Hello pill (e.g., `"Verification canceled"`).
    pub fn set_status_banner(&mut self, msg: Option<String>) {
        self.status_banner = msg;
    }

    /// Returns `true` when the Lock Screen is active.
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        self.locked
    }

    /// Returns `true` when the Lock Screen Dino game is actively running (acquires `"lockGame"` DND hold).
    #[must_use]
    pub const fn holds_game_dnd(&self) -> bool {
        self.locked && self.right_shows_dino && self.dino.is_actively_playing()
    }

    /// Steps Frost-Thaw reveal, M3 Windows Hello morphing clock, and Lock Screen Dino physics.
    pub fn tick(&mut self, dt_secs: f32, cfg: &LockScreenConfig, hello_verifying: bool) -> bool {
        if !self.locked {
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        if !cfg.enable_frost_thaw_reveal {
            self.reveal_spring.value = 1.0;
            self.reveal_spring.target = 1.0;
        } else if self.frames_swapped >= 2 {
            self.reveal_spring.set_target(1.0);
        }

        let mut anim = self.reveal_spring.step(dt);
        if hello_verifying {
            self.morph_clock += dt * 2.4;
            anim = true;
        } else {
            self.morph_clock += dt * 0.35;
        }
        if self.right_shows_dino && self.dino.tick(dt) {
            anim = true;
        }
        anim
    }

    /// Handles keyboard input while locked (`Enter` unlocks/requests Hello; `Space`/`Up`/`Down` drive Dino when playing).
    pub fn handle_key_down(
        &mut self,
        vk: u16,
        pressed: bool,
        use_windows_hello: bool,
        hello_available: bool,
    ) -> Option<LockScreenAction> {
        if !self.locked {
            return None;
        }

        if self.right_shows_dino {
            match vk {
                0x28 => {
                    self.dino.set_duck(pressed);
                    return None;
                }
                0x26 | 0x20 if pressed => {
                    self.dino.jump();
                    return None;
                }
                _ => {}
            }
        }

        if !pressed {
            return None;
        }

        match vk {
            0x0D | 0x20 => {
                if use_windows_hello && hello_available {
                    Some(LockScreenAction::RequestWindowsHello)
                } else {
                    Some(LockScreenAction::UnlockDirect)
                }
            }
            _ => None,
        }
    }

    /// Handles left-click actions on the 3-Column Lock Screen.
    pub fn handle_left_click(
        &mut self,
        px: f32,
        py: f32,
        use_windows_hello: bool,
        hello_available: bool,
    ) -> Option<LockScreenAction> {
        if !self.locked {
            return None;
        }
        if self.right_shows_dino && point_in_rect(px, py, self.dino_arena_rect) {
            self.dino.jump();
            return None;
        }
        let hit = self
            .click_regions
            .iter()
            .find(|(r, _)| point_in_rect(px, py, *r))
            .map(|(_, t)| t.clone())?;

        match hit {
            LockClickTarget::HelloUnlock => {
                if use_windows_hello && hello_available {
                    Some(LockScreenAction::RequestWindowsHello)
                } else {
                    Some(LockScreenAction::UnlockDirect)
                }
            }
            LockClickTarget::MediaPrev => Some(LockScreenAction::MediaPrev),
            LockClickTarget::MediaPlayPause => Some(LockScreenAction::MediaPlayPause),
            LockClickTarget::MediaNext => Some(LockScreenAction::MediaNext),
            LockClickTarget::ToggleSessionButtons => {
                self.show_session_controls = !self.show_session_controls;
                None
            }
            LockClickTarget::SessionSleep => Some(LockScreenAction::SessionSleep),
            LockClickTarget::SessionRestart => Some(LockScreenAction::SessionRestart),
            LockClickTarget::SessionShutdown => Some(LockScreenAction::SessionShutdown),
            LockClickTarget::ToggleRightDino => {
                self.right_shows_dino = !self.right_shows_dino;
                None
            }
            LockClickTarget::DinoSkin => {
                self.dino.toggle_skin();
                None
            }
        }
    }

    /// Registers a full-screen opaque hit rect whenever locked so desktop clicks are completely isolated.
    pub fn collect_hit_rect(&self, screen_w: f32, screen_h: f32, out: &mut Vec<HitRect>) {
        if !self.locked {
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

    /// Emits the complete 3-Column Frosted Lock Screen UI (`Weather`, `Halcyonfetch`, `Media`,
    /// `Clock + Pentagon Avatar + Windows Hello Pill`, `Resources + Session Power`, `Notifications / Dino`).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        cfg: &LockScreenConfig,
        data: &LockScreenDataContext<'_>,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
    ) {
        if !self.locked {
            return;
        }
        self.click_regions.clear();
        self.dino_arena_rect = [0.0; 4];

        let s = dpi_scale.clamp(1.0, 4.0);
        let reveal = if cfg.enable_frost_thaw_reveal {
            self.reveal_spring.value.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let settle_y = (1.0 - reveal) * 18.0 * s;

        // Subtle frosted smoked-quartz scrim reinforcing legibility over bright wallpapers.
        let mut scrim = palette.surface.to_f32_array();
        scrim[3] = 0.44;
        draw.push_rounded_rect(0.0, 0.0, screen_w, screen_h, 0.0, scrim, 0.0, [0.0; 4], 0.0);

        if reveal <= 0.02 {
            return;
        }

        let outer_pad = (48.0 * s).min(screen_w * 0.04);
        let col_gap = (28.0 * s).min(screen_w * 0.025);
        let landscape = screen_w >= 1040.0 * s;
        let inner_w = (screen_w - outer_pad * 2.0).max(320.0);
        let inner_h = (screen_h - outer_pad * 2.0).max(400.0);
        let top_y = outer_pad + settle_y;

        let mut card_bg = palette.surface_container.to_f32_array();
        card_bg[3] = 0.84 * reveal;
        let mut card_high = palette.surface_container_high.to_f32_array();
        card_high[3] = 0.90 * reveal;
        let mut card_border = palette.outline_variant.to_f32_array();
        card_border[3] = 0.42 * reveal;

        let (left_rect, center_rect, right_rect) = if landscape {
            let center_w = (360.0 * s).min(inner_w * 0.30);
            let side_w = ((inner_w - center_w - col_gap * 2.0) * 0.5).max(260.0 * s);
            let lx = outer_pad;
            let cx = lx + side_w + col_gap;
            let rx = cx + center_w + col_gap;
            (
                Some([lx, top_y, side_w, inner_h]),
                [cx, top_y, center_w, inner_h],
                Some([rx, top_y, side_w, inner_h]),
            )
        } else {
            let cw = inner_w.min(460.0 * s);
            (None, [(screen_w - cw) * 0.5, top_y, cw, inner_h], None)
        };

        // ================= LEFT COLUMN: Weather + Halcyonfetch + Media =================
        if let Some([lx, ly, lw, lh]) = left_rect {
            let mut cur_y = ly;
            let card_gap = 18.0 * s;

            // 1. Weather Card
            if cfg.show_weather_card {
                let wh = (182.0 * s).min(lh * 0.30);
                draw.push_rounded_rect(
                    lx,
                    cur_y,
                    lw,
                    wh,
                    26.0 * s,
                    card_bg,
                    1.0,
                    card_border,
                    16.0 * s,
                );
                let w_icon = match data.weather.condition {
                    halcyon_services::WeatherConditionKind::Clear => VectorIcon::WeatherSun,
                    _ => VectorIcon::WeatherCloud,
                };
                atlas.push_icon(
                    draw,
                    w_icon,
                    lx + 22.0 * s,
                    cur_y + 22.0 * s,
                    32.0 * s,
                    palette.primary.to_f32_array(),
                );
                let temp_str =
                    WeatherForecastSnapshot::format_temp(data.weather.temp_c, data.use_celsius);
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &temp_str,
                    lx + 66.0 * s,
                    cur_y + 18.0 * s,
                    30.0 * s,
                    palette.on_surface.to_f32_array(),
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &format!("{} • {}", data.weather.city, data.weather.condition_label),
                    lx + 22.0 * s,
                    cur_y + 62.0 * s,
                    13.0 * s,
                    palette.on_surface_variant.to_f32_array(),
                );
                let meta = format!(
                    "Humidity {}%   Wind {:.0} km/h",
                    data.weather.humidity_percent, data.weather.wind_kmh
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &meta,
                    lx + 22.0 * s,
                    cur_y + 84.0 * s,
                    11.5 * s,
                    palette.on_surface_variant.to_f32_array(),
                );

                // Compact 4-slot hourly strip
                let slots = data.weather.hourly.iter().take(4).collect::<Vec<_>>();
                if !slots.is_empty() {
                    let sw = (lw - 44.0 * s - 24.0 * s) / slots.len() as f32;
                    let sy = cur_y + wh - 62.0 * s;
                    for (i, slot) in slots.iter().enumerate() {
                        let sx = lx + 22.0 * s + i as f32 * (sw + 8.0 * s);
                        draw.push_rounded_rect(
                            sx,
                            sy,
                            sw,
                            46.0 * s,
                            12.0 * s,
                            card_high,
                            0.0,
                            [0.0; 4],
                            0.0,
                        );
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            &slot.hour_label,
                            sx + 10.0 * s,
                            sy + 7.0 * s,
                            10.5 * s,
                            palette.on_surface_variant.to_f32_array(),
                        );
                        let st =
                            WeatherForecastSnapshot::format_temp(slot.temp_c, data.use_celsius);
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            &st,
                            sx + 10.0 * s,
                            sy + 24.0 * s,
                            12.5 * s,
                            palette.primary.to_f32_array(),
                        );
                    }
                }
                cur_y += wh + card_gap;
            }

            // 2. Halcyonfetch Card
            if cfg.show_sysinfo_card {
                let fh = (232.0 * s).min(lh * 0.36);
                draw.push_rounded_rect(
                    lx,
                    cur_y,
                    lw,
                    fh,
                    26.0 * s,
                    card_bg,
                    1.0,
                    card_border,
                    16.0 * s,
                );
                draw.push_rounded_rect(
                    lx + 20.0 * s,
                    cur_y + 18.0 * s,
                    28.0 * s,
                    24.0 * s,
                    8.0 * s,
                    palette.primary.to_f32_array(),
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    ">",
                    lx + 29.0 * s,
                    cur_y + 22.0 * s,
                    13.0 * s,
                    palette.on_primary.to_f32_array(),
                );
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    "halcyonfetch.rs",
                    lx + 58.0 * s,
                    cur_y + 22.0 * s,
                    13.0 * s,
                    palette.on_surface.to_f32_array(),
                );
                atlas.push_icon(
                    draw,
                    VectorIcon::HalcyonLogo,
                    lx + lw - 42.0 * s,
                    cur_y + 18.0 * s,
                    22.0 * s,
                    palette.primary.to_f32_array(),
                );

                let batt_line = match data.power_source {
                    PowerSource::Ac => "PWR : AC Wall Power".to_string(),
                    PowerSource::DcBattery { percent, .. } => format!("BATT: {percent}% (DC)"),
                };
                let rows = [
                    format!("OS  : {}", data.os_label),
                    format!("WM  : {}", data.wm_label),
                    format!("GPU : {}", truncate_str(data.gpu_adapter_name, 26)),
                    format!("USER: {}", data.user_name),
                    format!("UP  : {}", data.uptime_label),
                    batt_line,
                ];
                let mut ry = cur_y + 56.0 * s;
                for line in &rows {
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        line,
                        lx + 22.0 * s,
                        ry,
                        12.0 * s,
                        palette.on_surface_variant.to_f32_array(),
                    );
                    ry += 21.0 * s;
                }

                // 8 theme palette swatches along the bottom of HalcyonfetchCard
                let swatches = [
                    palette.primary,
                    palette.secondary,
                    palette.tertiary,
                    palette.success,
                    palette.warning,
                    palette.error,
                    palette.on_surface_variant,
                    palette.on_surface,
                ];
                let sw_size = 18.0 * s;
                let sw_gap = 10.0 * s;
                let total_sw =
                    swatches.len() as f32 * sw_size + (swatches.len() - 1) as f32 * sw_gap;
                let sw_x0 = lx + (lw - total_sw) * 0.5;
                let sw_y = cur_y + fh - 32.0 * s;
                for (i, c) in swatches.iter().enumerate() {
                    draw.push_rounded_rect(
                        sw_x0 + i as f32 * (sw_size + sw_gap),
                        sw_y,
                        sw_size,
                        sw_size,
                        6.0 * s,
                        c.to_f32_array(),
                        0.0,
                        [0.0; 4],
                        0.0,
                    );
                }
                cur_y += fh + card_gap;
            }

            // 3. Media Transport Card (fills remaining left column height)
            if cfg.show_media_card {
                let mh = (ly + lh - cur_y).max(148.0 * s);
                draw.push_rounded_rect(
                    lx,
                    cur_y,
                    lw,
                    mh,
                    26.0 * s,
                    card_bg,
                    1.0,
                    card_border,
                    16.0 * s,
                );
                let title = data
                    .media
                    .map(|m| m.title.as_str())
                    .filter(|t| !t.is_empty())
                    .unwrap_or("Nothing playing");
                let artist = data
                    .media
                    .map(|m| m.artist.as_str())
                    .filter(|a| !a.is_empty())
                    .unwrap_or("Start media playback for controls");
                let playing = data.media.is_some_and(|m| m.is_playing);

                let t_clip = truncate_str(title, 30);
                let (tw, _) = atlas.measure_text(FontFace::DisplaySans, &t_clip, 17.0 * s);
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &t_clip,
                    lx + (lw - tw) * 0.5,
                    cur_y + 28.0 * s,
                    17.0 * s,
                    palette.primary.to_f32_array(),
                );
                let a_clip = truncate_str(artist, 36);
                let (aw, _) = atlas.measure_text(FontFace::DisplaySans, &a_clip, 12.5 * s);
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &a_clip,
                    lx + (lw - aw) * 0.5,
                    cur_y + 54.0 * s,
                    12.5 * s,
                    palette.on_surface_variant.to_f32_array(),
                );

                // Track progress bar
                let prog = data
                    .media
                    .filter(|m| m.duration_secs > 0.5)
                    .map(|m| (m.position_secs / m.duration_secs) as f32)
                    .unwrap_or(0.0);
                draw.push_progress_bar(
                    lx + 28.0 * s,
                    cur_y + 82.0 * s,
                    lw - 56.0 * s,
                    5.0 * s,
                    prog,
                    false,
                    card_high,
                    palette.primary.to_f32_array(),
                );

                // Prev / Play-Pause / Next tactile buttons
                let btn_h = 40.0 * s;
                let side_bw = 44.0 * s;
                let mid_bw = 74.0 * s;
                let bgap = 12.0 * s;
                let row_w = side_bw * 2.0 + mid_bw + bgap * 2.0;
                let bx0 = lx + (lw - row_w) * 0.5;
                let by = cur_y + mh - btn_h - 24.0 * s;

                let prev_r = [bx0, by, side_bw, btn_h];
                let play_r = [bx0 + side_bw + bgap, by, mid_bw, btn_h];
                let next_r = [play_r[0] + mid_bw + bgap, by, side_bw, btn_h];

                draw.push_rounded_rect(
                    prev_r[0],
                    prev_r[1],
                    prev_r[2],
                    prev_r[3],
                    20.0 * s,
                    card_high,
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_icon(
                    draw,
                    VectorIcon::MediaPrev,
                    prev_r[0] + 13.0 * s,
                    prev_r[1] + 11.0 * s,
                    18.0 * s,
                    palette.on_surface.to_f32_array(),
                );
                self.click_regions
                    .push((prev_r, LockClickTarget::MediaPrev));

                draw.push_rounded_rect(
                    play_r[0],
                    play_r[1],
                    play_r[2],
                    play_r[3],
                    20.0 * s,
                    palette.primary.to_f32_array(),
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_icon(
                    draw,
                    if playing {
                        VectorIcon::MediaPause
                    } else {
                        VectorIcon::MediaPlay
                    },
                    play_r[0] + (mid_bw - 18.0 * s) * 0.5,
                    play_r[1] + 11.0 * s,
                    18.0 * s,
                    palette.on_primary.to_f32_array(),
                );
                self.click_regions
                    .push((play_r, LockClickTarget::MediaPlayPause));

                draw.push_rounded_rect(
                    next_r[0],
                    next_r[1],
                    next_r[2],
                    next_r[3],
                    20.0 * s,
                    card_high,
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_icon(
                    draw,
                    VectorIcon::MediaNext,
                    next_r[0] + 13.0 * s,
                    next_r[1] + 11.0 * s,
                    18.0 * s,
                    palette.on_surface.to_f32_array(),
                );
                self.click_regions
                    .push((next_r, LockClickTarget::MediaNext));
            }
        }

        // ================= CENTER COLUMN: Clock + Pentagon Avatar + Windows Hello Pill =================
        {
            let [cx, cy, cw, ch] = center_rect;
            let now_local = Local::now();
            let time_str = now_local.format("%H:%M").to_string();
            let date_str = now_local
                .format("%A • %d %b")
                .to_string()
                .to_ascii_uppercase();

            let clock_px = 78.0 * s;
            let (tw, _) = atlas.measure_text(FontFace::MonoTabular, &time_str, clock_px);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &time_str,
                cx + (cw - tw) * 0.5,
                cy + 26.0 * s,
                clock_px,
                palette.on_surface.to_f32_array(),
            );

            let (dw, _) = atlas.measure_text(FontFace::DisplaySans, &date_str, 15.0 * s);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &date_str,
                cx + (cw - dw) * 0.5,
                cy + 118.0 * s,
                15.0 * s,
                palette.primary.to_f32_array(),
            );

            // Pentagon M3 Avatar Frame centered vertically
            let avatar_size = 138.0 * s;
            let ax = cx + (cw - avatar_size) * 0.5;
            let ay = cy + (ch * 0.36).max(168.0 * s);
            let shape_a = if data.hello_verifying { 3 } else { 4 };
            let shape_b = if data.hello_verifying { 2 } else { 1 };
            let morph_t = if data.hello_verifying {
                (self.morph_clock.sin() * 0.5 + 0.5).clamp(0.0, 1.0)
            } else {
                0.08
            };
            draw.push_m3_morph_shape(
                ax,
                ay,
                avatar_size,
                shape_a,
                shape_b,
                morph_t,
                if data.hello_verifying {
                    self.morph_clock * 0.8
                } else {
                    0.0
                },
                palette.primary_container.to_f32_array(),
                2.5 * s,
                palette.primary.to_f32_array(),
            );

            if let Some(av_uv) = sprites.uv_for("lock:avatar") {
                let inset = 22.0 * s;
                draw.push_sprite_quad(
                    ax + inset,
                    ay + inset,
                    avatar_size - inset * 2.0,
                    avatar_size - inset * 2.0,
                    av_uv,
                    [1.0, 1.0, 1.0, reveal],
                );
            } else {
                let initial = data
                    .user_name
                    .chars()
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| "H".to_string());
                let (iw, _) = atlas.measure_text(FontFace::DisplaySans, &initial, 46.0 * s);
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &initial,
                    ax + (avatar_size - iw) * 0.5,
                    ay + (avatar_size - 48.0 * s) * 0.5,
                    46.0 * s,
                    palette.on_primary_container.to_f32_array(),
                );
            }

            // Greeting pill
            let greeting = format!("Welcome back, {}", data.user_name);
            let (gw, _) = atlas.measure_text(FontFace::DisplaySans, &greeting, 16.0 * s);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &greeting,
                cx + (cw - gw) * 0.5,
                ay + avatar_size + 22.0 * s,
                16.0 * s,
                palette.on_surface.to_f32_array(),
            );

            // Morphing Windows Hello Authentication Pill
            let pill_w = (cw - 24.0 * s).min(316.0 * s);
            let pill_h = 54.0 * s;
            let px = cx + (cw - pill_w) * 0.5;
            let py = ay + avatar_size + 58.0 * s;
            let pill_fill = if data.hello_verifying {
                palette.secondary.to_f32_array()
            } else {
                palette.primary.to_f32_array()
            };
            let pill_fg = if data.hello_verifying {
                palette.on_secondary.to_f32_array()
            } else {
                palette.on_primary.to_f32_array()
            };
            draw.push_rounded_rect(
                px,
                py,
                pill_w,
                pill_h,
                27.0 * s,
                pill_fill,
                0.0,
                [0.0; 4],
                14.0 * s,
            );
            let pill_icon = if cfg.use_windows_hello && data.hello_available {
                VectorIcon::Fingerprint
            } else {
                VectorIcon::Lock
            };
            atlas.push_icon(
                draw,
                pill_icon,
                px + 18.0 * s,
                py + (pill_h - 22.0 * s) * 0.5,
                22.0 * s,
                pill_fg,
            );
            let pill_label = if data.hello_verifying {
                "Verifying Windows Hello..."
            } else if cfg.use_windows_hello && data.hello_available {
                "Unlock with Windows Hello"
            } else {
                "Click or Press Enter to Unlock"
            };
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                pill_label,
                px + 50.0 * s,
                py + (pill_h - 14.5 * s) * 0.5,
                14.5 * s,
                pill_fg,
            );
            self.click_regions
                .push(([px, py, pill_w, pill_h], LockClickTarget::HelloUnlock));

            // Status / Hint message below Hello Pill
            let status_txt = self
                .status_banner
                .as_deref()
                .unwrap_or(data.hello_status_label);
            let clipped_status = truncate_str(status_txt, 42);
            let (sw, _) = atlas.measure_text(FontFace::MonoTabular, &clipped_status, 11.5 * s);
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &clipped_status,
                cx + (cw - sw) * 0.5,
                py + pill_h + 16.0 * s,
                11.5 * s,
                palette.on_surface_variant.to_f32_array(),
            );

            // Subtle Panic Restore invariant footer
            let panic_hint = "Panic Restore: Ctrl+Shift+Alt+R";
            let (hw, _) = atlas.measure_text(FontFace::MonoTabular, panic_hint, 10.5 * s);
            let mut hint_col = palette.on_surface_variant.to_f32_array();
            hint_col[3] = 0.65;
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                panic_hint,
                cx + (cw - hw) * 0.5,
                cy + ch - 22.0 * s,
                10.5 * s,
                hint_col,
            );
        }

        // ================= RIGHT COLUMN: Resources + Session Controls & NotifDock / Dino =================
        if let Some([rx, ry, rw, rh]) = right_rect {
            let mut cur_y = ry;
            let card_gap = 18.0 * s;

            // 1. ResourcesCard (CPU, RAM, Disk rings + Session Power toggle)
            if cfg.show_resources_card {
                let resh = (182.0 * s).min(rh * 0.30);
                draw.push_rounded_rect(
                    rx,
                    cur_y,
                    rw,
                    resh,
                    26.0 * s,
                    card_bg,
                    1.0,
                    card_border,
                    16.0 * s,
                );

                // Top header + Power controls flip chip
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    if self.show_session_controls {
                        "Session Power"
                    } else {
                        "System Telemetry"
                    },
                    rx + 22.0 * s,
                    cur_y + 18.0 * s,
                    13.5 * s,
                    palette.on_surface.to_f32_array(),
                );
                let pbtn = [rx + rw - 118.0 * s, cur_y + 14.0 * s, 96.0 * s, 26.0 * s];
                draw.push_rounded_rect(
                    pbtn[0],
                    pbtn[1],
                    pbtn[2],
                    pbtn[3],
                    13.0 * s,
                    card_high,
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_icon(
                    draw,
                    VectorIcon::Power,
                    pbtn[0] + 8.0 * s,
                    pbtn[1] + 6.0 * s,
                    14.0 * s,
                    palette.secondary.to_f32_array(),
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    if self.show_session_controls {
                        "Stats"
                    } else {
                        "Power"
                    },
                    pbtn[0] + 28.0 * s,
                    pbtn[1] + 6.0 * s,
                    11.5 * s,
                    palette.on_surface.to_f32_array(),
                );
                self.click_regions
                    .push((pbtn, LockClickTarget::ToggleSessionButtons));

                if self.show_session_controls {
                    let b_gap = 12.0 * s;
                    let bw = (rw - 44.0 * s - b_gap * 2.0) / 3.0;
                    let bh = 86.0 * s;
                    let by = cur_y + 62.0 * s;
                    let ops = [
                        (
                            "Sleep",
                            VectorIcon::SleepMoon,
                            palette.primary.to_f32_array(),
                            LockClickTarget::SessionSleep,
                        ),
                        (
                            "Restart",
                            VectorIcon::Restart,
                            palette.secondary.to_f32_array(),
                            LockClickTarget::SessionRestart,
                        ),
                        (
                            "Shutdown",
                            VectorIcon::Power,
                            palette.error.to_f32_array(),
                            LockClickTarget::SessionShutdown,
                        ),
                    ];
                    for (i, (label, icon, col, target)) in ops.into_iter().enumerate() {
                        let bx = rx + 22.0 * s + i as f32 * (bw + b_gap);
                        let rect = [bx, by, bw, bh];
                        draw.push_rounded_rect(
                            bx,
                            by,
                            bw,
                            bh,
                            18.0 * s,
                            card_high,
                            1.0,
                            card_border,
                            0.0,
                        );
                        atlas.push_icon(
                            draw,
                            icon,
                            bx + (bw - 24.0 * s) * 0.5,
                            by + 18.0 * s,
                            24.0 * s,
                            col,
                        );
                        let (lw, _) = atlas.measure_text(FontFace::DisplaySans, label, 12.5 * s);
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            label,
                            bx + (bw - lw) * 0.5,
                            by + 54.0 * s,
                            12.5 * s,
                            palette.on_surface.to_f32_array(),
                        );
                        self.click_regions.push((rect, target));
                    }
                } else {
                    let ram_pct = if data.telemetry.ram_total_bytes > 0 {
                        (data.telemetry.ram_used_bytes as f32
                            / data.telemetry.ram_total_bytes as f32)
                            * 100.0
                    } else {
                        0.0
                    };
                    let gauges = [
                        (
                            "CPU",
                            data.telemetry.cpu_percent,
                            palette.primary.to_f32_array(),
                            VectorIcon::Cpu,
                        ),
                        (
                            "RAM",
                            ram_pct,
                            palette.tertiary.to_f32_array(),
                            VectorIcon::Memory,
                        ),
                        (
                            "DISK",
                            data.telemetry.disk_used_percent,
                            palette.secondary.to_f32_array(),
                            VectorIcon::Storage,
                        ),
                    ];
                    let g_size = (88.0 * s).min((rw - 72.0 * s) / 3.0);
                    let g_gap = ((rw - 44.0 * s) - g_size * 3.0) * 0.5;
                    let gy = cur_y + 56.0 * s;
                    for (i, (lbl, pct, col, icon)) in gauges.iter().enumerate() {
                        let gx = rx + 22.0 * s + i as f32 * (g_size + g_gap);
                        draw.push_ring_gauge(
                            gx,
                            gy,
                            g_size,
                            7.0 * s,
                            (*pct / 100.0).clamp(0.0, 1.0),
                            *col,
                            card_high,
                        );
                        atlas.push_icon(
                            draw,
                            *icon,
                            gx + (g_size - 16.0 * s) * 0.5,
                            gy + 18.0 * s,
                            16.0 * s,
                            *col,
                        );
                        let val_txt = format!("{:.0}%", pct.clamp(0.0, 100.0));
                        let (vw, _) = atlas.measure_text(FontFace::MonoTabular, &val_txt, 14.0 * s);
                        atlas.push_text(
                            draw,
                            FontFace::MonoTabular,
                            &val_txt,
                            gx + (g_size - vw) * 0.5,
                            gy + 40.0 * s,
                            14.0 * s,
                            palette.on_surface.to_f32_array(),
                        );
                        let (lw, _) = atlas.measure_text(FontFace::DisplaySans, lbl, 10.5 * s);
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            lbl,
                            gx + (g_size - lw) * 0.5,
                            gy + g_size + 4.0 * s,
                            10.5 * s,
                            palette.on_surface_variant.to_f32_array(),
                        );
                    }
                }
                cur_y += resh + card_gap;
            }

            // 2. Notifications & Playable Dino/Kurukuru Flip Dock
            if cfg.show_notifications_and_dino {
                let nh = (ry + rh - cur_y).max(200.0 * s);
                draw.push_rounded_rect(
                    rx,
                    cur_y,
                    rw,
                    nh,
                    26.0 * s,
                    card_bg,
                    1.0,
                    card_border,
                    16.0 * s,
                );
                let header_label = if self.right_shows_dino {
                    format!("{} Runner (DND Held)", self.dino.skin.label())
                } else if data.notifications.is_empty() {
                    "Notifications".to_string()
                } else {
                    format!("{} Notifications", data.notifications.len())
                };
                atlas.push_text(
                    draw,
                    FontFace::MonoTabular,
                    &header_label,
                    rx + 22.0 * s,
                    cur_y + 20.0 * s,
                    12.5 * s,
                    palette.on_surface_variant.to_f32_array(),
                );

                let flip_btn = [rx + rw - 118.0 * s, cur_y + 14.0 * s, 96.0 * s, 26.0 * s];
                draw.push_rounded_rect(
                    flip_btn[0],
                    flip_btn[1],
                    flip_btn[2],
                    flip_btn[3],
                    13.0 * s,
                    card_high,
                    0.0,
                    [0.0; 4],
                    0.0,
                );
                atlas.push_icon(
                    draw,
                    if self.right_shows_dino {
                        VectorIcon::Bell
                    } else {
                        VectorIcon::DinoGame
                    },
                    flip_btn[0] + 8.0 * s,
                    flip_btn[1] + 6.0 * s,
                    14.0 * s,
                    palette.primary.to_f32_array(),
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    if self.right_shows_dino {
                        "Alerts"
                    } else {
                        "Dino"
                    },
                    flip_btn[0] + 28.0 * s,
                    flip_btn[1] + 6.0 * s,
                    11.5 * s,
                    palette.on_surface.to_f32_array(),
                );
                self.click_regions
                    .push((flip_btn, LockClickTarget::ToggleRightDino));

                if self.right_shows_dino {
                    let skin_btn = [rx + 22.0 * s, cur_y + 50.0 * s, 118.0 * s, 24.0 * s];
                    draw.push_rounded_rect(
                        skin_btn[0],
                        skin_btn[1],
                        skin_btn[2],
                        skin_btn[3],
                        12.0 * s,
                        card_high,
                        0.0,
                        [0.0; 4],
                        0.0,
                    );
                    atlas.push_text(
                        draw,
                        FontFace::DisplaySans,
                        &format!("Skin: {}", self.dino.skin.label()),
                        skin_btn[0] + 10.0 * s,
                        skin_btn[1] + 5.0 * s,
                        11.0 * s,
                        palette.on_surface.to_f32_array(),
                    );
                    self.click_regions
                        .push((skin_btn, LockClickTarget::DinoSkin));

                    let arena = [
                        rx + 18.0 * s,
                        cur_y + 84.0 * s,
                        rw - 36.0 * s,
                        (nh - 106.0 * s).max(120.0 * s),
                    ];
                    self.dino_arena_rect = arena;
                    self.dino
                        .emit_draw_primitives(draw, atlas, sprites, palette, arena, dpi_scale);
                } else if data.notifications.is_empty() {
                    let empty = "All clear — no unread alerts";
                    let (ew, _) = atlas.measure_text(FontFace::DisplaySans, empty, 13.5 * s);
                    atlas.push_text(
                        draw,
                        FontFace::DisplaySans,
                        empty,
                        rx + (rw - ew) * 0.5,
                        cur_y + nh * 0.5,
                        13.5 * s,
                        palette.on_surface_variant.to_f32_array(),
                    );
                } else {
                    let mut ny = cur_y + 56.0 * s;
                    let item_h = 64.0 * s;
                    for notif in data.notifications.iter().take(5) {
                        if ny + item_h > cur_y + nh - 14.0 * s {
                            break;
                        }
                        draw.push_rounded_rect(
                            rx + 18.0 * s,
                            ny,
                            rw - 36.0 * s,
                            item_h,
                            14.0 * s,
                            card_high,
                            0.0,
                            [0.0; 4],
                            0.0,
                        );
                        let hdr = format!(
                            "{} • {}",
                            truncate_str(&notif.app_name, 16),
                            truncate_str(&notif.title, 26)
                        );
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            &hdr,
                            rx + 30.0 * s,
                            ny + 11.0 * s,
                            12.5 * s,
                            palette.on_surface.to_f32_array(),
                        );
                        let body = truncate_str(&notif.body, 42);
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            &body,
                            rx + 30.0 * s,
                            ny + 34.0 * s,
                            11.5 * s,
                            palette.on_surface_variant.to_f32_array(),
                        );
                        ny += item_h + 10.0 * s;
                    }
                }
            }
        }
    }
}

fn point_in_rect(px: f32, py: f32, r: [f32; 4]) -> bool {
    px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3]
}

fn truncate_str(raw: &str, max_chars: usize) -> String {
    let mut it = raw.chars();
    let out: String = it.by_ref().take(max_chars).collect();
    if it.next().is_some() {
        format!("{out}...")
    } else {
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_theme::builtin_preset;

    #[test]
    fn lock_screen_frost_thaw_three_column_layout_and_hello_trigger_work() {
        let mut lock = LockScreenState::new();
        let cfg = LockScreenConfig::default();
        lock.lock();
        assert!(lock.is_locked());
        lock.note_frame_presented();
        lock.note_frame_presented();
        for _ in 0..30 {
            lock.tick(0.016, &cfg, false);
        }

        assert_eq!(
            lock.handle_key_down(0x0D, true, true, true),
            Some(LockScreenAction::RequestWindowsHello)
        );
        assert_eq!(
            lock.handle_key_down(0x0D, true, false, false),
            Some(LockScreenAction::UnlockDirect)
        );

        let palette = builtin_preset("halcyon-quartz", true);
        let weather = WeatherForecastSnapshot::offline_placeholder("Dhaka");
        let telem = TelemetrySnapshot::default();
        let ctx = LockScreenDataContext {
            user_name: "ShadowStriker",
            os_label: "Windows 11 Pro",
            wm_label: "Halcyon Hybrid",
            gpu_adapter_name: "Intel Iris Xe",
            uptime_label: "2h 14m",
            power_source: PowerSource::Ac,
            weather: &weather,
            use_celsius: true,
            telemetry: &telem,
            media: None,
            notifications: &[],
            hello_available: true,
            hello_verifying: false,
            hello_status_label: "Windows Hello Ready",
        };
        let mut draw = UiDrawList::with_capacity(256);
        let mut atlas = GlyphAtlas::new();
        let sprites = SpriteAtlas::new();
        lock.emit_draw_primitives(
            &mut draw, &mut atlas, &sprites, &palette, &cfg, &ctx, 1920.0, 1080.0, 1.0,
        );
        assert!(draw.len() > 35);
    }
}
