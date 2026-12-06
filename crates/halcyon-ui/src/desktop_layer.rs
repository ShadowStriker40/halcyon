//! Desktop Immersion Layer (`#![deny(unsafe_code)]`):
//! - Live static & animated GIF wallpaper decoder (`WallpaperDeckPlayer`) with Gaming/DC/Maximized auto-pause
//! - Optional foreground subject Depth-Clock mask synthesis (`enable_depth_clock_layer`)
//! - Adaptive Caelestia Desktop Clock (`Google Sans Flex` + tabular `JetBrains Mono`)
//! - 3-line Synced Floating Desktop Lyrics (LRCLIB + smooth spring slide)
//! - Symmetric Bottom-Edge WASAPI Audio Visualizer (sleeps at 0 FPS when silent)
//! - Material 3 Morphing Desktop Shapes (`Mode 4` polar SDF)
//! - Optional Bad Apple silhouette frame generator driving `badapple_mask.wgsl`.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use chrono::Local;
use image::codecs::gif::GifDecoder;
use image::imageops::FilterType;
use image::AnimationDecoder;

use halcyon_audio::SpectrumFrame;
use halcyon_config::{BackgroundConfig, GpuPowerConfig, ScreenEdge};
use halcyon_gpu::{EffectiveRenderMode, PowerSource, RenderBudget};
use halcyon_services::{lyric_window_at, MediaSessionSnapshot, SyncedLyricLine};
use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Single decoded wallpaper frame stored in compact straight-RGBA8.
#[derive(Debug, Clone)]
pub struct DecodedWallpaperFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

/// Manages static PNG/JPEG/WebP/BMP & multi-frame animated GIF wallpapers plus Depth-Clock mask.
#[derive(Debug, Default)]
pub struct WallpaperDeckPlayer {
    active_path: Option<PathBuf>,
    frames: Vec<DecodedWallpaperFrame>,
    current_frame: usize,
    accum_ms: f32,
    gpu_dirty: bool,
    depth_mask_dirty: bool,
    depth_mask_rgba: Option<(u32, u32, Vec<u8>)>,
}

impl WallpaperDeckPlayer {
    /// Creates an empty wallpaper deck player.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the currently loaded wallpaper path, if any.
    #[must_use]
    pub fn active_path(&self) -> Option<&Path> {
        self.active_path.as_deref()
    }

    /// Returns `true` when more than one animated frame is loaded.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Marks the active frame dirty so `ShellCompositor::upload_wallpaper_backdrop` re-uploads after resize.
    pub fn mark_gpu_dirty(&mut self) {
        if !self.frames.is_empty() {
            self.gpu_dirty = true;
        }
    }

    /// Loads a static image or multi-frame animated GIF wallpaper cleanly (downscaling huge sources
    /// to at most `1920x1080` so RAM stays lean and Dual-Kawase blur stays razor-fast).
    pub fn load_wallpaper(&mut self, path: &Path) -> bool {
        if self.active_path.as_deref() == Some(path) && !self.frames.is_empty() {
            return true;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        let mut loaded_frames = Vec::new();
        if ext == "gif" {
            if let Ok(file) = File::open(path) {
                if let Ok(decoder) = GifDecoder::new(BufReader::new(file)) {
                    let frames_iter = decoder.into_frames();
                    for frame in frames_iter.take(90).flatten() {
                        let (num, den) = frame.delay().numer_denom_ms();
                        let delay_ms = num.checked_div(den).unwrap_or(66).clamp(24, 500);
                        let buf = frame.into_buffer();
                        let (w, h, rgba) = resize_cap_rgba(&buf, 960, 540);
                        loaded_frames.push(DecodedWallpaperFrame {
                            width: w,
                            height: h,
                            rgba,
                            delay_ms,
                        });
                    }
                }
            }
        } else if let Ok(img) = image::open(path) {
            let rgba_img = img.into_rgba8();
            let (w, h, rgba) = resize_cap_rgba(&rgba_img, 1920, 1080);
            loaded_frames.push(DecodedWallpaperFrame {
                width: w,
                height: h,
                rgba,
                delay_ms: 1000,
            });
        }

        if loaded_frames.is_empty() {
            return false;
        }

        self.depth_mask_rgba = Some(synthesize_depth_clock_foreground(&loaded_frames[0]));
        self.depth_mask_dirty = true;
        self.frames = loaded_frames;
        self.current_frame = 0;
        self.accum_ms = 0.0;
        self.active_path = Some(path.to_path_buf());
        self.gpu_dirty = true;
        true
    }

    /// Evaluates whether animated/video wallpaper playback must pause at 0% GPU.
    #[must_use]
    pub fn should_pause_animation(
        bg: &BackgroundConfig,
        gpu_cfg: &GpuPowerConfig,
        budget: &RenderBudget,
        power: PowerSource,
        has_maximized_or_fullscreen: bool,
    ) -> bool {
        if !bg.enable_video_wallpapers || !budget.allow_shader_wallpapers {
            return true;
        }
        if budget.effective_mode == EffectiveRenderMode::GamingSuspended {
            return true;
        }
        if matches!(power, PowerSource::DcBattery { .. })
            && gpu_cfg.battery.pause_video_wallpapers_on_dc
        {
            return true;
        }
        if bg.auto_pause_video_when_maximized && has_maximized_or_fullscreen {
            return true;
        }
        false
    }

    /// Advances animated GIF frame timing when unpaused. Returns `true` when a new frame is ready.
    pub fn tick(&mut self, dt_secs: f32, paused: bool) -> bool {
        if self.frames.len() <= 1 || paused {
            return false;
        }
        let delay = self.frames[self.current_frame].delay_ms.max(24) as f32;
        self.accum_ms += dt_secs * 1000.0;
        if self.accum_ms >= delay {
            self.accum_ms -= delay;
            self.current_frame = (self.current_frame + 1) % self.frames.len();
            self.gpu_dirty = true;
            return true;
        }
        false
    }

    /// Returns the active frame if it needs uploading to `ShellCompositor::upload_wallpaper_backdrop`.
    pub fn take_dirty_frame(&mut self) -> Option<&DecodedWallpaperFrame> {
        if !self.gpu_dirty || self.frames.is_empty() {
            return None;
        }
        self.gpu_dirty = false;
        self.frames.get(self.current_frame)
    }

    /// Syncs the synthesized Depth-Clock foreground subject silhouette into `SpriteAtlas`.
    pub fn sync_depth_mask_into_sprites(&mut self, sprites: &mut SpriteAtlas) {
        if !self.depth_mask_dirty {
            return;
        }
        if let Some((w, h, ref rgba)) = self.depth_mask_rgba {
            let _ = sprites.upsert_dynamic_rgba("desktop:depth_fg", w, h, rgba);
        }
        self.depth_mask_dirty = false;
    }
}

fn resize_cap_rgba(img: &image::RgbaImage, max_w: u32, max_h: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = img.dimensions();
    if w <= max_w && h <= max_h {
        return (w, h, img.as_raw().clone());
    }
    let scale = (max_w as f32 / w.max(1) as f32).min(max_h as f32 / h.max(1) as f32);
    let nw = ((w as f32 * scale).round() as u32).clamp(1, max_w);
    let nh = ((h as f32 * scale).round() as u32).clamp(1, max_h);
    let resized = image::imageops::resize(img, nw, nh, FilterType::Triangle);
    (nw, nh, resized.into_raw())
}

/// Synthesizes a compact `128x64` foreground horizon/subject cutout from the upper-center clock region
/// so `enable_depth_clock_layer` realistically layers dark/high-contrast foreground peaks over the clock base.
fn synthesize_depth_clock_foreground(frame: &DecodedWallpaperFrame) -> (u32, u32, Vec<u8>) {
    let out_w = 128u32;
    let out_h = 64u32;
    let mut out = vec![0u8; (out_w * out_h * 4) as usize];
    if frame.width < 4 || frame.height < 4 {
        return (out_w, out_h, out);
    }

    // Sample the upper-center 50%x30% band where the Desktop Clock sits.
    let roi_x0 = frame.width / 4;
    let roi_w = (frame.width / 2).max(1);
    let roi_y0 = frame.height / 10;
    let roi_h = (frame.height / 3).max(1);

    // Compute average sky luminance along the top 25% of the ROI.
    let mut sky_luma_sum = 0.0f32;
    let mut sky_samples = 0u32;
    for sy in 0..(out_h / 4) {
        let fy = roi_y0 + (sy * roi_h / out_h);
        for sx in 0..out_w {
            let fx = roi_x0 + (sx * roi_w / out_w);
            let idx =
                ((fy.min(frame.height - 1) * frame.width + fx.min(frame.width - 1)) * 4) as usize;
            if idx + 2 < frame.rgba.len() {
                let luma = 0.2126 * f32::from(frame.rgba[idx])
                    + 0.7152 * f32::from(frame.rgba[idx + 1])
                    + 0.0722 * f32::from(frame.rgba[idx + 2]);
                sky_luma_sum += luma;
                sky_samples += 1;
            }
        }
    }
    let sky_luma = if sky_samples > 0 {
        sky_luma_sum / sky_samples as f32
    } else {
        128.0
    };

    // Lower 55% of the clock band: pixels with strong luminance separation from sky become foreground depth mask.
    for sy in 0..out_h {
        let v_norm = sy as f32 / out_h as f32;
        if v_norm < 0.42 {
            continue;
        }
        let fy = roi_y0 + (sy * roi_h / out_h);
        for sx in 0..out_w {
            let fx = roi_x0 + (sx * roi_w / out_w);
            let idx =
                ((fy.min(frame.height - 1) * frame.width + fx.min(frame.width - 1)) * 4) as usize;
            if idx + 2 >= frame.rgba.len() {
                continue;
            }
            let r = frame.rgba[idx];
            let g = frame.rgba[idx + 1];
            let b = frame.rgba[idx + 2];
            let luma = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
            let diff = (luma - sky_luma).abs();
            let height_weight = ((v_norm - 0.42) / 0.58).clamp(0.0, 1.0);
            let alpha = ((diff - 26.0) / 44.0).clamp(0.0, 1.0) * height_weight * 0.88;
            let dst = ((sy * out_w + sx) * 4) as usize;
            out[dst] = r;
            out[dst + 1] = g;
            out[dst + 2] = b;
            out[dst + 3] = (alpha * 255.0).round() as u8;
        }
    }

    (out_w, out_h, out)
}

/// Live data inputs for `DesktopLayerState::emit_draw_primitives`.
pub struct DesktopLayerData<'a> {
    pub media: Option<&'a MediaSessionSnapshot>,
    pub lyrics: &'a [SyncedLyricLine],
    pub spectrum: &'a SpectrumFrame,
    pub any_window_maximized: bool,
    pub bar_edge: ScreenEdge,
    pub bar_thickness_px: f32,
    pub dock_reserved_bottom_px: f32,
}

/// Pure-Rust desktop immersion widget state (Clock, Floating Lyrics, Edge Visualizer, M3 Shapes, Bad Apple).
#[derive(Debug, Clone)]
pub struct DesktopLayerState {
    pub anim_clock: f32,
    pub morph_clock: f32,
    pub last_lyric_index: Option<usize>,
    pub lyric_slide_spring: Spring1D,
    pub bad_apple_clock: f32,
    bad_apple_buf: Vec<u8>,
}

impl Default for DesktopLayerState {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopLayerState {
    /// Creates a new desktop immersion layer controller.
    #[must_use]
    pub fn new() -> Self {
        Self {
            anim_clock: 0.0,
            morph_clock: 0.0,
            last_lyric_index: None,
            lyric_slide_spring: Spring1D::new(0.0, 260.0, 26.0),
            bad_apple_clock: 0.0,
            bad_apple_buf: vec![0u8; 160 * 120],
        }
    }

    /// Steps desktop animations only when enabled & allowed by `RenderBudget` (preserving 0-FPS idle).
    pub fn tick(
        &mut self,
        dt_secs: f32,
        cfg: &BackgroundConfig,
        budget: &RenderBudget,
        media_playing: bool,
        active_lyric_index: Option<usize>,
        audio_audible: bool,
    ) -> bool {
        let dt = dt_secs.clamp(0.0, 0.05);
        let mut animating = false;

        if cfg.show_floating_lyrics && media_playing {
            if active_lyric_index != self.last_lyric_index {
                self.last_lyric_index = active_lyric_index;
                self.lyric_slide_spring.value = 1.0;
                self.lyric_slide_spring.set_target(0.0);
            }
            if self.lyric_slide_spring.step(dt) {
                animating = true;
            }
        }

        if cfg.show_m3_desktop_shapes && budget.allow_shader_wallpapers {
            let speed = if media_playing { 0.85 } else { 0.32 };
            self.morph_clock += dt * speed;
            self.anim_clock += dt;
            animating = true;
        }

        if cfg.show_edge_audio_visualizer && audio_audible && budget.visualizer_fps_cap > 0 {
            self.anim_clock += dt;
            animating = true;
        }

        if cfg.enable_bad_apple_easter_egg && budget.allow_shader_wallpapers {
            self.bad_apple_clock += dt;
            animating = true;
        }

        animating
    }

    /// Generates the current `160x120` high-contrast monochrome Bad Apple silhouette mask frame
    /// feeding `ShellCompositor::update_bad_apple_mask`.
    pub fn render_bad_apple_mask_frame(&mut self) -> (u32, u32, &[u8]) {
        let w = 160u32;
        let h = 120u32;
        if self.bad_apple_buf.len() != (w * h) as usize {
            self.bad_apple_buf.resize((w * h) as usize, 0);
        }
        let t = self.bad_apple_clock;
        let cx = 0.5 + 0.18 * (t * 0.9).sin();
        let cy = 0.5 + 0.12 * (t * 0.7).cos();

        for y in 0..h {
            let ny = y as f32 / h as f32;
            for x in 0..w {
                let nx = x as f32 / w as f32;
                let dx = (nx - cx) * (w as f32 / h as f32);
                let dy = ny - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let angle = dy.atan2(dx);
                let wave = 0.28
                    + 0.09 * (angle * 3.0 + t * 2.2).sin()
                    + 0.05 * (angle * 5.0 - t * 3.1).cos();
                let ribbon = ((nx * 4.5 + t * 1.4).sin() * 0.18 + 0.52 - ny).abs();
                let mask_val = if dist < wave || ribbon < 0.06 {
                    245u8
                } else {
                    12u8
                };
                self.bad_apple_buf[(y * w + x) as usize] = mask_val;
            }
        }
        (w, h, &self.bad_apple_buf)
    }

    /// Emits desktop immersion primitives (Clock + Depth mask, Floating Lyrics, Edge Visualizer, M3 Shapes).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        cfg: &BackgroundConfig,
        data: &DesktopLayerData<'_>,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
    ) {
        let s = dpi_scale.clamp(1.0, 4.0);
        let hide_for_max = data.any_window_maximized;

        // 1. Optional Material 3 Morphing Desktop Shapes (ambient expressive cluster).
        if cfg.show_m3_desktop_shapes && budget.allow_shader_wallpapers && !hide_for_max {
            let phase = self.morph_clock;
            let shape_a = (phase.floor() as u32 % 5) as u8;
            let shape_b = (shape_a + 1) % 5;
            let morph_t = phase.fract();
            let beat_pulse = if data.spectrum.is_audible {
                1.0 + data.spectrum.beat_intensity.clamp(0.0, 1.0) * 0.12
            } else {
                1.0
            };

            let blob_size = 210.0 * s * beat_pulse;
            let bx = screen_w - blob_size - 68.0 * s;
            let by = 84.0 * s;
            let mut primary_fill = palette.primary_container.to_f32_array();
            primary_fill[3] = 0.24;
            let mut primary_border = palette.primary.to_f32_array();
            primary_border[3] = 0.45;
            draw.push_m3_morph_shape(
                bx,
                by,
                blob_size,
                shape_a,
                shape_b,
                morph_t,
                phase * 0.45,
                primary_fill,
                1.5 * s,
                primary_border,
            );

            let small_size = 112.0 * s;
            let mut sec_fill = palette.tertiary_container.to_f32_array();
            sec_fill[3] = 0.22;
            let mut sec_border = palette.tertiary.to_f32_array();
            sec_border[3] = 0.36;
            draw.push_m3_morph_shape(
                bx - 42.0 * s,
                by + blob_size * 0.62,
                small_size,
                (shape_a + 2) % 5,
                (shape_b + 2) % 5,
                morph_t,
                -phase * 0.6,
                sec_fill,
                1.2 * s,
                sec_border,
            );
        }

        // 2. Adaptive Caelestia Desktop Clock (+ optional Depth-Clock foreground mask).
        if cfg.show_desktop_clock && !hide_for_max {
            let now_local = Local::now();
            let hour_str = now_local.format("%H").to_string();
            let min_str = now_local.format("%M").to_string();
            let month_str = now_local.format("%B").to_string().to_ascii_uppercase();
            let day_num = now_local.format("%d").to_string();
            let weekday_str = now_local.format("%A").to_string();

            let clock_w = (460.0 * s).min(screen_w * 0.72);
            let clock_h = 132.0 * s;
            let cx = (screen_w - clock_w) * 0.5;
            let top_offset = if matches!(data.bar_edge, ScreenEdge::Top) {
                data.bar_thickness_px + 42.0 * s
            } else {
                54.0 * s
            };
            let cy = top_offset;

            let mut plate_bg = palette.surface.to_f32_array();
            plate_bg[3] = 0.42;
            let mut plate_border = palette.outline_variant.to_f32_array();
            plate_border[3] = 0.35;
            draw.push_rounded_rect(
                cx,
                cy,
                clock_w,
                clock_h,
                26.0 * s,
                plate_bg,
                1.0,
                plate_border,
                14.0 * s,
            );

            let time_px = 68.0 * s;
            let (hw, _) = atlas.measure_text(FontFace::MonoTabular, &hour_str, time_px);
            let (cw, _) = atlas.measure_text(FontFace::MonoTabular, ":", time_px);
            let (mw, _) = atlas.measure_text(FontFace::MonoTabular, &min_str, time_px);
            let tx = cx + 28.0 * s;
            let ty = cy + (clock_h - time_px) * 0.46;

            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &hour_str,
                tx,
                ty,
                time_px,
                palette.primary.to_f32_array(),
            );
            let mut colon_col = palette.tertiary.to_f32_array();
            colon_col[3] = 0.85;
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                ":",
                tx + hw + 2.0 * s,
                ty - 4.0 * s,
                time_px,
                colon_col,
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &min_str,
                tx + hw + cw + 4.0 * s,
                ty,
                time_px,
                palette.secondary.to_f32_array(),
            );

            let div_x = tx + hw + cw + mw + 22.0 * s;
            let mut div_col = palette.primary.to_f32_array();
            div_col[3] = 0.65;
            draw.push_rounded_rect(
                div_x,
                cy + 26.0 * s,
                3.5 * s,
                clock_h - 52.0 * s,
                2.0 * s,
                div_col,
                0.0,
                [0.0; 4],
                0.0,
            );

            let dx = div_x + 18.0 * s;
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &month_str,
                dx,
                cy + 24.0 * s,
                14.0 * s,
                palette.secondary.to_f32_array(),
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &day_num,
                dx,
                cy + 46.0 * s,
                34.0 * s,
                palette.on_surface.to_f32_array(),
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &weekday_str,
                dx,
                cy + 88.0 * s,
                15.0 * s,
                palette.on_surface_variant.to_f32_array(),
            );

            // Foreground depth-layer occlusion pass overlapping bottom clock band when enabled.
            if cfg.enable_depth_clock_layer {
                if let Some(depth_uv) = sprites.uv_for("desktop:depth_fg") {
                    draw.push_sprite_quad(
                        cx,
                        cy,
                        clock_w,
                        clock_h,
                        depth_uv,
                        [1.0, 1.0, 1.0, 0.92],
                    );
                }
            }
        }

        // 3. 3-Line Synced Floating Desktop Lyrics (LRCLIB + smooth spring slide).
        if cfg.show_floating_lyrics && !hide_for_max {
            if let Some(media) = data.media {
                if media.is_playing && !data.lyrics.is_empty() {
                    let pos_ms = (media.position_secs.max(0.0) * 1000.0) as u64;
                    let (prev_l, cur_l, next_l, _) = lyric_window_at(data.lyrics, pos_ms);

                    let lw = (540.0 * s).min(screen_w * 0.74);
                    let lh = 132.0 * s;
                    let lx = (screen_w - lw) * 0.5;
                    let ly = screen_h - data.dock_reserved_bottom_px - lh - 72.0 * s;

                    let mut bg = palette.surface_container.to_f32_array();
                    bg[3] = 0.56;
                    let mut border = palette.outline_variant.to_f32_array();
                    border[3] = 0.4;
                    draw.push_rounded_rect(lx, ly, lw, lh, 20.0 * s, bg, 1.0, border, 10.0 * s);

                    atlas.push_icon(
                        draw,
                        VectorIcon::LyricsNote,
                        lx + 14.0 * s,
                        ly + 14.0 * s,
                        14.0 * s,
                        palette.primary.to_f32_array(),
                    );

                    let slide_px = self.lyric_slide_spring.value * 16.0 * s;
                    let mut muted = palette.on_surface_variant.to_f32_array();
                    muted[3] = 0.62;

                    if let Some(p_txt) = prev_l {
                        let clipped = truncate_label(p_txt, 56);
                        let (pw, _) = atlas.measure_text(FontFace::DisplaySans, &clipped, 13.0 * s);
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            &clipped,
                            lx + (lw - pw) * 0.5,
                            ly + 18.0 * s + slide_px * 0.6,
                            13.0 * s,
                            muted,
                        );
                    }
                    if let Some(c_txt) = cur_l {
                        let clipped = truncate_label(c_txt, 46);
                        let (cw, _) = atlas.measure_text(FontFace::DisplaySans, &clipped, 20.0 * s);
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            &clipped,
                            lx + (lw - cw) * 0.5,
                            ly + 50.0 * s + slide_px,
                            20.0 * s,
                            palette.primary.to_f32_array(),
                        );
                    }
                    if let Some(n_txt) = next_l {
                        let clipped = truncate_label(n_txt, 56);
                        let (nw, _) = atlas.measure_text(FontFace::DisplaySans, &clipped, 13.0 * s);
                        atlas.push_text(
                            draw,
                            FontFace::DisplaySans,
                            &clipped,
                            lx + (lw - nw) * 0.5,
                            ly + 92.0 * s + slide_px * 0.8,
                            13.0 * s,
                            muted,
                        );
                    }
                }
            }
        }

        // 4. Symmetric Bottom-Edge WASAPI Audio Visualizer.
        if cfg.show_edge_audio_visualizer
            && data.spectrum.is_audible
            && budget.visualizer_fps_cap > 0
            && !hide_for_max
        {
            let bars = &data.spectrum.bars;
            if !bars.is_empty() {
                let left_margin = if matches!(data.bar_edge, ScreenEdge::Left) {
                    data.bar_thickness_px + 24.0 * s
                } else {
                    24.0 * s
                };
                let right_margin = if matches!(data.bar_edge, ScreenEdge::Right) {
                    data.bar_thickness_px + 24.0 * s
                } else {
                    24.0 * s
                };
                let usable_w = (screen_w - left_margin - right_margin).max(64.0);
                let base_y = screen_h - data.dock_reserved_bottom_px - 10.0 * s;
                let max_bar_h = 68.0 * s;
                let half_count = bars.len().min(32);
                let total_slots = half_count * 2;
                let slot_w = usable_w / total_slots as f32;
                let bar_w = (slot_w * 0.62).clamp(2.0, 12.0 * s);
                let center_x = left_margin + usable_w * 0.5;

                let mut bar_col = palette.primary.to_f32_array();
                bar_col[3] = 0.68;
                let mut tip_col = palette.secondary.to_f32_array();
                tip_col[3] = 0.92;

                for (i, &val) in bars.iter().take(half_count).enumerate() {
                    let bh = (val.clamp(0.0, 1.0) * max_bar_h).max(2.0 * s);
                    let offset = (i as f32 + 0.5) * slot_w;
                    let lx = center_x - offset - bar_w * 0.5;
                    let rx = center_x + offset - bar_w * 0.5;
                    let by = base_y - bh;
                    let rad = (bar_w * 0.45).min(4.0 * s);

                    draw.push_rounded_rect(lx, by, bar_w, bh, rad, bar_col, 0.0, [0.0; 4], 0.0);
                    draw.push_rounded_rect(rx, by, bar_w, bh, rad, bar_col, 0.0, [0.0; 4], 0.0);
                    draw.push_rounded_rect(
                        lx,
                        by,
                        bar_w,
                        2.5 * s,
                        1.5,
                        tip_col,
                        0.0,
                        [0.0; 4],
                        0.0,
                    );
                    draw.push_rounded_rect(
                        rx,
                        by,
                        bar_w,
                        2.5 * s,
                        1.5,
                        tip_col,
                        0.0,
                        [0.0; 4],
                        0.0,
                    );
                }
            }
        }
    }
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_config::{GpuPowerConfig, HalcyonConfig};
    use halcyon_gpu::PowerGovernor;
    use halcyon_theme::builtin_preset;

    #[test]
    fn wallpaper_animation_pauses_on_dc_gaming_and_maximized_windows() {
        let bg = BackgroundConfig::default();
        let gpu_cfg = GpuPowerConfig::default();
        let gov = PowerGovernor::new(gpu_cfg.clone(), 120);
        let budget = gov.evaluate();

        assert!(!WallpaperDeckPlayer::should_pause_animation(
            &bg,
            &gpu_cfg,
            &budget,
            PowerSource::Ac,
            false
        ));
        assert!(WallpaperDeckPlayer::should_pause_animation(
            &bg,
            &gpu_cfg,
            &budget,
            PowerSource::Ac,
            true
        ));
        assert!(WallpaperDeckPlayer::should_pause_animation(
            &bg,
            &gpu_cfg,
            &budget,
            PowerSource::DcBattery {
                percent: 50,
                windows_battery_saver: false,
            },
            false
        ));
    }

    #[test]
    fn desktop_layer_emits_clock_lyrics_visualizer_m3_shapes_and_bad_apple_mask() {
        let mut cfg = HalcyonConfig::default();
        cfg.background.show_desktop_clock = true;
        cfg.background.show_floating_lyrics = true;
        cfg.background.show_edge_audio_visualizer = true;
        cfg.background.show_m3_desktop_shapes = true;
        cfg.background.enable_bad_apple_easter_egg = true;

        let palette = builtin_preset("halcyon-quartz", true);
        let budget = PowerGovernor::new(cfg.gpu_power.clone(), 120).evaluate();
        let mut layer = DesktopLayerState::new();
        assert!(layer.tick(0.016, &cfg.background, &budget, true, Some(0), true));

        let (bw, bh, mask) = layer.render_bad_apple_mask_frame();
        assert_eq!((bw, bh), (160, 120));
        assert_eq!(mask.len(), 160 * 120);

        let mut draw = UiDrawList::with_capacity(128);
        let mut atlas = GlyphAtlas::new();
        let sprites = SpriteAtlas::new();
        let media = MediaSessionSnapshot {
            app_id: "Spotify".to_string(),
            title: "Starlight".to_string(),
            artist: "Muse".to_string(),
            album: "BH&R".to_string(),
            is_playing: true,
            position_secs: 13.0,
            duration_secs: 240.0,
        };
        let lyrics = vec![
            SyncedLyricLine {
                timestamp_ms: 5_000,
                text: "Far away".to_string(),
            },
            SyncedLyricLine {
                timestamp_ms: 12_000,
                text: "This ship is taking me far away".to_string(),
            },
        ];
        let spectrum = SpectrumFrame {
            bars: vec![0.4; 24],
            beat_intensity: 0.7,
            is_audible: true,
        };
        let data = DesktopLayerData {
            media: Some(&media),
            lyrics: &lyrics,
            spectrum: &spectrum,
            any_window_maximized: false,
            bar_edge: ScreenEdge::Left,
            bar_thickness_px: 44.0,
            dock_reserved_bottom_px: 12.0,
        };
        layer.emit_draw_primitives(
            &mut draw,
            &mut atlas,
            &sprites,
            &palette,
            &budget,
            &cfg.background,
            &data,
            1920.0,
            1080.0,
            1.0,
        );
        assert!(draw.len() > 20);
    }
}
