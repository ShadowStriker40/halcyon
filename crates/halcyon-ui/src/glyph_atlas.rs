//! Pure-Rust `ab_glyph` font & 32-icon uniform-stroke procedural SDF vector atlas.
//!
//! Enforces `DESIGN.md` typography & iconography discipline:
//! - `Google Sans Flex` for display/UI labels
//! - `JetBrains Mono` for tabular numerals (`'tnum' 1`) with zero layout jitter
//! - Uniform-stroke geometric vector icons — zero emoji characters in structural UI.

use std::collections::HashMap;
use std::path::Path;

use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont};
use serde::{Deserialize, Serialize};

use crate::primitives::UiDrawList;

/// Default square texture dimension (`2048x2048` `R8Unorm` = 4 MB VRAM).
pub const ATLAS_DIM: u32 = 2048;

/// Which bundled typeface family to render text with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontFace {
    DisplaySans,
    MonoTabular,
}

/// Complete catalog of 70 uniform-stroke geometric vector icons rasterized into the atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VectorIcon {
    HalcyonLogo,
    Wifi,
    Ethernet,
    VolumeHigh,
    VolumeMuted,
    Microphone,
    Bluetooth,
    Battery,
    BatteryCharging,
    PeripheralGamepad,
    NightLight,
    Lock,
    PrivacyShield,
    Bell,
    BellDnd,
    Cpu,
    Memory,
    Storage,
    Network,
    Gpu,
    WeatherSun,
    WeatherCloud,
    Notes,
    Shortcuts,
    ScreenCapture,
    KeepAwakeCup,
    Power,
    ChevronUp,
    ChevronDown,
    LayoutFloating,
    LayoutTiling,
    ShowDesktopStrip,
    Search,
    Calculator,
    Clipboard,
    Wallpaper,
    Terminal,
    MediaPlay,
    MediaPause,
    MediaPrev,
    MediaNext,
    Brightness,
    Palette,
    Calendar,
    Folder,
    Copy,
    Check,
    Close,
    Download,
    Sparkles,
    RobotAi,
    DinoGame,
    TimerClock,
    RecordDot,
    ShareNearby,
    Pin,
    Maximize,
    Minimize,
    Refresh,
    Send,
    NewsFeed,
    DesktopIcons,
    OcrText,
    VisualLens,
    Eyedropper,
    Fingerprint,
    LyricsNote,
    CatPet,
    SleepMoon,
    Restart,
}

impl VectorIcon {
    /// Complete ordered slice of all 70 built-in geometric vector icons.
    pub const ALL: &'static [Self] = &[
        Self::HalcyonLogo,
        Self::Wifi,
        Self::Ethernet,
        Self::VolumeHigh,
        Self::VolumeMuted,
        Self::Microphone,
        Self::Bluetooth,
        Self::Battery,
        Self::BatteryCharging,
        Self::PeripheralGamepad,
        Self::NightLight,
        Self::Lock,
        Self::PrivacyShield,
        Self::Bell,
        Self::BellDnd,
        Self::Cpu,
        Self::Memory,
        Self::Storage,
        Self::Network,
        Self::Gpu,
        Self::WeatherSun,
        Self::WeatherCloud,
        Self::Notes,
        Self::Shortcuts,
        Self::ScreenCapture,
        Self::KeepAwakeCup,
        Self::Power,
        Self::ChevronUp,
        Self::ChevronDown,
        Self::LayoutFloating,
        Self::LayoutTiling,
        Self::ShowDesktopStrip,
        Self::Search,
        Self::Calculator,
        Self::Clipboard,
        Self::Wallpaper,
        Self::Terminal,
        Self::MediaPlay,
        Self::MediaPause,
        Self::MediaPrev,
        Self::MediaNext,
        Self::Brightness,
        Self::Palette,
        Self::Calendar,
        Self::Folder,
        Self::Copy,
        Self::Check,
        Self::Close,
        Self::Download,
        Self::Sparkles,
        Self::RobotAi,
        Self::DinoGame,
        Self::TimerClock,
        Self::RecordDot,
        Self::ShareNearby,
        Self::Pin,
        Self::Maximize,
        Self::Minimize,
        Self::Refresh,
        Self::Send,
        Self::NewsFeed,
        Self::DesktopIcons,
        Self::OcrText,
        Self::VisualLens,
        Self::Eyedropper,
        Self::Fingerprint,
        Self::LyricsNote,
        Self::CatPet,
        Self::SleepMoon,
        Self::Restart,
    ];
}

/// Cached glyph placement metrics inside the `R8Unorm` texture atlas.
#[derive(Debug, Clone, Copy)]
pub struct CachedGlyph {
    pub uv_rect: [f32; 4],
    pub offset_x: f32,
    pub offset_y: f32,
    pub width: f32,
    pub height: f32,
    pub advance_x: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: FontFace,
    ch: char,
    size_tenths: u16,
}

/// CPU-backed shelf-packed `R8Unorm` font & vector icon atlas ready for zero-copy GPU upload.
pub struct GlyphAtlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    shelf_x: u32,
    shelf_y: u32,
    shelf_h: u32,
    dirty: bool,
    sans_font: Option<FontArc>,
    mono_font: Option<FontArc>,
    glyphs: HashMap<GlyphKey, CachedGlyph>,
    icons: HashMap<VectorIcon, [f32; 4]>,
}

impl Default for GlyphAtlas {
    fn default() -> Self {
        Self::new()
    }
}

impl GlyphAtlas {
    /// Creates an empty `1024x1024` atlas and pre-rasterizes all 32 crisp SDF `VectorIcon` glyphs.
    #[must_use]
    pub fn new() -> Self {
        let mut atlas = Self {
            width: ATLAS_DIM,
            height: ATLAS_DIM,
            pixels: vec![0u8; (ATLAS_DIM * ATLAS_DIM) as usize],
            shelf_x: 1,
            shelf_y: 1,
            shelf_h: 0,
            dirty: true,
            sans_font: None,
            mono_font: None,
            glyphs: HashMap::new(),
            icons: HashMap::new(),
        };
        atlas.bake_all_vector_icons(32);
        atlas
    }

    /// Loads `Google Sans Flex` and `JetBrains Mono` from `fonts_dir` when present on disk.
    pub fn load_bundled_fonts(&mut self, fonts_dir: &Path) {
        let sans_candidates = [
            "GoogleSansFlex-VariableFont_GRAD,ROND,opsz,slnt,wdth,wght.ttf",
            "GoogleSansFlex.ttf",
        ];
        for name in sans_candidates {
            let path = fonts_dir.join(name);
            if let Some(font) = std::fs::read(&path)
                .ok()
                .and_then(|bytes| FontArc::try_from_vec(bytes).ok())
            {
                self.sans_font = Some(font);
                break;
            }
        }

        let mono_candidates = ["JetBrainsMono-Medium.ttf", "JetBrainsMono-Regular.ttf"];
        for name in mono_candidates {
            let path = fonts_dir.join(name);
            if let Some(font) = std::fs::read(&path)
                .ok()
                .and_then(|bytes| FontArc::try_from_vec(bytes).ok())
            {
                self.mono_font = Some(font);
                break;
            }
        }
    }

    /// Loads font bytes directly (used in unit tests and embedded resource workflows).
    pub fn load_font_bytes(&mut self, face: FontFace, bytes: Vec<u8>) -> bool {
        if let Ok(font) = FontArc::try_from_vec(bytes) {
            match face {
                FontFace::DisplaySans => self.sans_font = Some(font),
                FontFace::MonoTabular => self.mono_font = Some(font),
            }
            true
        } else {
            false
        }
    }

    /// Returns whether the requested font face has been loaded.
    #[must_use]
    pub fn has_font(&self, face: FontFace) -> bool {
        match face {
            FontFace::DisplaySans => self.sans_font.is_some(),
            FontFace::MonoTabular => self.mono_font.is_some(),
        }
    }

    /// Atlas width & height in texels.
    #[must_use]
    pub const fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Raw `R8Unorm` pixel buffer for `wgpu::Queue::write_texture`.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns `true` if new glyphs were rasterized since the last GPU upload.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Clears the dirty flag after uploading to GPU.
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Returns the normalized UV rect `[u0, v0, u1, v1]` for a built-in geometric `VectorIcon`.
    #[must_use]
    pub fn icon_uv(&self, icon: VectorIcon) -> [f32; 4] {
        self.icons.get(&icon).copied().unwrap_or([0.0; 4])
    }

    /// Measures single-line horizontal width and line height for `text` at `px_size`.
    pub fn measure_text(&mut self, face: FontFace, text: &str, px_size: f32) -> (f32, f32) {
        let mut width = 0.0_f32;
        for ch in text.chars() {
            let g = self.ensure_glyph(face, ch, px_size);
            width += g.advance_x;
        }
        (width, px_size * 1.2)
    }

    /// Appends batched `R8Unorm` glyph quads for `text` anchored at `(origin_x, baseline_y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_text(
        &mut self,
        draw: &mut UiDrawList,
        face: FontFace,
        text: &str,
        origin_x: f32,
        top_y: f32,
        px_size: f32,
        color: [f32; 4],
    ) -> f32 {
        let mut pen_x = origin_x;
        let baseline_y = top_y + px_size * 0.84;
        for ch in text.chars() {
            let g = self.ensure_glyph(face, ch, px_size);
            if g.width > 0.0 && g.height > 0.0 {
                draw.push_atlas_quad(
                    (pen_x + g.offset_x).round(),
                    (baseline_y + g.offset_y).round(),
                    g.width,
                    g.height,
                    g.uv_rect,
                    color,
                );
            }
            pen_x += g.advance_x;
        }
        pen_x - origin_x
    }

    /// Appends a crisp uniform-stroke `VectorIcon` quad centered inside `(x, y, size, size)`.
    pub fn push_icon(
        &self,
        draw: &mut UiDrawList,
        icon: VectorIcon,
        x: f32,
        y: f32,
        size: f32,
        color: [f32; 4],
    ) {
        let uv = self.icon_uv(icon);
        draw.push_atlas_quad(x, y, size, size, uv, color);
    }

    fn ensure_glyph(&mut self, face: FontFace, ch: char, px_size: f32) -> CachedGlyph {
        let clamped_px = px_size.clamp(8.0, 96.0);
        let size_tenths = (clamped_px * 10.0).round() as u16;
        let key = GlyphKey {
            face,
            ch,
            size_tenths,
        };
        if let Some(&cached) = self.glyphs.get(&key) {
            return cached;
        }

        let font = match face {
            FontFace::MonoTabular => self.mono_font.as_ref().or(self.sans_font.as_ref()),
            FontFace::DisplaySans => self.sans_font.as_ref().or(self.mono_font.as_ref()),
        }
        .cloned();

        let Some(font) = font else {
            let fallback_advance = if matches!(face, FontFace::MonoTabular) {
                clamped_px * 0.6
            } else {
                clamped_px * 0.54
            };
            let empty = CachedGlyph {
                uv_rect: [0.0; 4],
                offset_x: 0.0,
                offset_y: 0.0,
                width: 0.0,
                height: 0.0,
                advance_x: fallback_advance,
            };
            self.glyphs.insert(key, empty);
            return empty;
        };

        let scale = PxScale::from(clamped_px);
        let scaled = font.as_scaled(scale);
        let glyph_id = font.glyph_id(ch);
        let mut advance_x = scaled.h_advance(glyph_id);

        // Enforce strict tabular numeral advance for MonoTabular digits (`'tnum' 1`).
        if matches!(face, FontFace::MonoTabular) && ch.is_ascii_digit() {
            advance_x = scaled.h_advance(font.glyph_id('0'));
        }

        let positioned = glyph_id.with_scale_and_position(scale, point(0.0, 0.0));
        let cached = if let Some(outlined) = font.outline_glyph(positioned) {
            let bb = outlined.px_bounds();
            let gw = (bb.width().ceil() as u32).max(1);
            let gh = (bb.height().ceil() as u32).max(1);
            let mut bitmap = vec![0u8; (gw * gh) as usize];
            outlined.draw(|x, y, cov| {
                let idx = (y * gw + x) as usize;
                if idx < bitmap.len() {
                    bitmap[idx] = (cov.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            });
            let uv_rect = self.pack_bitmap(gw, gh, &bitmap).unwrap_or([0.0; 4]);
            CachedGlyph {
                uv_rect,
                offset_x: bb.min.x,
                offset_y: bb.min.y,
                width: gw as f32,
                height: gh as f32,
                advance_x,
            }
        } else {
            CachedGlyph {
                uv_rect: [0.0; 4],
                offset_x: 0.0,
                offset_y: 0.0,
                width: 0.0,
                height: 0.0,
                advance_x,
            }
        };

        self.glyphs.insert(key, cached);
        cached
    }

    fn pack_bitmap(&mut self, w: u32, h: u32, data: &[u8]) -> Option<[f32; 4]> {
        let pad = 2u32;
        if self.shelf_x + w + pad >= self.width {
            self.shelf_x = 1;
            self.shelf_y = self.shelf_y.saturating_add(self.shelf_h + pad);
            self.shelf_h = 0;
        }
        if self.shelf_y + h + pad >= self.height {
            return None;
        }

        let ox = self.shelf_x;
        let oy = self.shelf_y;
        for row in 0..h {
            let dst_start = ((oy + row) * self.width + ox) as usize;
            let src_start = (row * w) as usize;
            let len = w as usize;
            if dst_start + len <= self.pixels.len() && src_start + len <= data.len() {
                self.pixels[dst_start..dst_start + len]
                    .copy_from_slice(&data[src_start..src_start + len]);
            }
        }

        self.shelf_x += w + pad;
        self.shelf_h = self.shelf_h.max(h);
        self.dirty = true;

        let inv_w = 1.0 / self.width as f32;
        let inv_h = 1.0 / self.height as f32;
        Some([
            ox as f32 * inv_w,
            oy as f32 * inv_h,
            (ox + w) as f32 * inv_w,
            (oy + h) as f32 * inv_h,
        ])
    }

    fn bake_all_vector_icons(&mut self, size: u32) {
        for &icon in VectorIcon::ALL {
            let bmp = rasterize_vector_icon(icon, size);
            if let Some(uv) = self.pack_bitmap(size, size, &bmp) {
                self.icons.insert(icon, uv);
            }
        }
    }
}

/// Evaluates a crisp uniform-stroke SDF (`[-1.0..=1.0]` normalized coordinate space) for every icon.
fn rasterize_vector_icon(icon: VectorIcon, size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size) as usize];
    let stroke = 0.085_f32;
    let aa = 2.0 / size as f32;

    for y in 0..size {
        for x in 0..size {
            let nx = ((x as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let ny = ((y as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let d = icon_sdf(icon, nx, ny, stroke);
            let cov = (1.0 - smoothstep(-aa, aa, d)).clamp(0.0, 1.0);
            out[(y * size + x) as usize] = (cov * 255.0).round() as u8;
        }
    }
    out
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

fn sd_box_outline(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - hw + r;
    let qy = py.abs() - hh + r;
    let d = qx.max(qy).min(0.0) + (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - r;
    d.abs()
}

fn icon_sdf(icon: VectorIcon, x: f32, y: f32, s: f32) -> f32 {
    let len = (x * x + y * y).sqrt();
    match icon {
        VectorIcon::HalcyonLogo => {
            // Precision faceted quartz diamond + inner aperture ring.
            let diamond = (x.abs() + y.abs() - 0.72).abs() * 0.707 - s;
            let inner = (len - 0.24).abs() - s * 0.9;
            diamond.min(inner)
        }
        VectorIcon::Wifi => {
            let dot = ((x * x + (y - 0.52).powi(2)).sqrt()) - s * 1.4;
            let a1 = if y < 0.35 && x.abs() < (0.55 - y) * 1.15 {
                ((x * x + (y - 0.55).powi(2)).sqrt() - 0.45).abs() - s
            } else {
                1.0
            };
            let a2 = if y < 0.2 && x.abs() < (0.55 - y) * 1.15 {
                ((x * x + (y - 0.55).powi(2)).sqrt() - 0.80).abs() - s
            } else {
                1.0
            };
            dot.min(a1).min(a2)
        }
        VectorIcon::Ethernet => {
            let outer = sd_box_outline(x, y - 0.05, 0.65, 0.50, 0.12) - s;
            let pin1 = sd_segment(x, y, -0.25, -0.45, -0.25, -0.15) - s * 0.8;
            let pin2 = sd_segment(x, y, 0.25, -0.45, 0.25, -0.15) - s * 0.8;
            outer.min(pin1).min(pin2)
        }
        VectorIcon::VolumeHigh => {
            let cone = sd_segment(x, y, -0.58, -0.22, -0.16, -0.52)
                .min(sd_segment(x, y, -0.16, -0.52, -0.16, 0.52))
                .min(sd_segment(x, y, -0.16, 0.52, -0.58, 0.22))
                .min(sd_segment(x, y, -0.58, -0.22, -0.58, 0.22))
                - s;
            let wave = if x > 0.05 {
                ((x * x + y * y).sqrt() - 0.48).abs() - s
            } else {
                1.0
            };
            cone.min(wave)
        }
        VectorIcon::VolumeMuted => {
            let cone = sd_box_outline(x + 0.35, y, 0.22, 0.32, 0.06) - s;
            let slash1 = sd_segment(x, y, 0.12, -0.32, 0.66, 0.32) - s;
            let slash2 = sd_segment(x, y, 0.66, -0.32, 0.12, 0.32) - s;
            cone.min(slash1).min(slash2)
        }
        VectorIcon::Microphone => {
            let capsule = sd_box_outline(x, y + 0.14, 0.24, 0.40, 0.22) - s;
            let stand = sd_segment(x, y, 0.0, 0.32, 0.0, 0.72)
                .min(sd_segment(x, y, -0.30, 0.72, 0.30, 0.72))
                - s;
            capsule.min(stand)
        }
        VectorIcon::Bluetooth => {
            let spine = sd_segment(x, y, 0.0, -0.72, 0.0, 0.72) - s;
            let top = sd_segment(x, y, 0.0, -0.72, 0.46, -0.32)
                .min(sd_segment(x, y, 0.46, -0.32, -0.36, 0.36))
                - s;
            let bot = sd_segment(x, y, 0.0, 0.72, 0.46, 0.32)
                .min(sd_segment(x, y, 0.46, 0.32, -0.36, -0.36))
                - s;
            spine.min(top).min(bot)
        }
        VectorIcon::Battery => {
            let body = sd_box_outline(x + 0.06, y, 0.62, 0.36, 0.10) - s;
            let cap = sd_segment(x, y, 0.76, -0.14, 0.76, 0.14) - s;
            body.min(cap)
        }
        VectorIcon::BatteryCharging => {
            let body = sd_box_outline(x + 0.06, y, 0.62, 0.36, 0.10) - s;
            let bolt = sd_segment(x, y, 0.08, -0.22, -0.14, 0.02)
                .min(sd_segment(x, y, -0.14, 0.02, 0.14, 0.02))
                .min(sd_segment(x, y, 0.14, 0.02, -0.08, 0.22))
                - s * 0.85;
            body.min(bolt)
        }
        VectorIcon::PeripheralGamepad => {
            let hull = sd_box_outline(x, y, 0.68, 0.42, 0.26) - s;
            let dpad = sd_segment(x, y, -0.40, 0.0, -0.18, 0.0)
                .min(sd_segment(x, y, -0.29, -0.11, -0.29, 0.11))
                - s * 0.8;
            let btn = ((x - 0.30).powi(2) + (y - 0.05).powi(2)).sqrt() - s * 1.1;
            hull.min(dpad).min(btn)
        }
        VectorIcon::NightLight => {
            let outer = (len - 0.58).abs() - s;
            let cut = ((x - 0.28).powi(2) + (y + 0.22).powi(2)).sqrt() - 0.46;
            outer.max(-cut)
        }
        VectorIcon::Lock => {
            let body = sd_box_outline(x, y - 0.22, 0.50, 0.40, 0.10) - s;
            let shackle = if y < -0.16 {
                ((x * x + (y + 0.20).powi(2)).sqrt() - 0.30).abs() - s
            } else {
                1.0
            };
            body.min(shackle)
        }
        VectorIcon::PrivacyShield => {
            let top = sd_segment(x, y, -0.52, -0.52, 0.52, -0.52) - s;
            let left = sd_segment(x, y, -0.52, -0.52, -0.44, 0.16)
                .min(sd_segment(x, y, -0.44, 0.16, 0.0, 0.68))
                - s;
            let right = sd_segment(x, y, 0.52, -0.52, 0.44, 0.16)
                .min(sd_segment(x, y, 0.44, 0.16, 0.0, 0.68))
                - s;
            top.min(left).min(right)
        }
        VectorIcon::Bell => {
            let dome = sd_box_outline(x, y + 0.04, 0.46, 0.46, 0.36) - s;
            let brim = sd_segment(x, y, -0.62, 0.44, 0.62, 0.44) - s;
            let clapper = ((x * x + (y - 0.64).powi(2)).sqrt()) - s * 1.2;
            dome.min(brim).min(clapper)
        }
        VectorIcon::BellDnd => {
            let bell = icon_sdf(VectorIcon::Bell, x, y, s);
            let slash = sd_segment(x, y, -0.65, -0.65, 0.65, 0.65) - s;
            bell.min(slash)
        }
        VectorIcon::Cpu => {
            let die = sd_box_outline(x, y, 0.46, 0.46, 0.08) - s;
            let core = sd_box_outline(x, y, 0.18, 0.18, 0.04) - s * 0.8;
            let pins = sd_segment(x.abs(), y.abs(), 0.48, 0.22, 0.72, 0.22).min(sd_segment(
                x.abs(),
                y.abs(),
                0.22,
                0.48,
                0.22,
                0.72,
            )) - s * 0.8;
            die.min(core).min(pins)
        }
        VectorIcon::Memory => {
            let stick = sd_box_outline(x, y, 0.66, 0.36, 0.06) - s;
            let chip1 = sd_box_outline(x + 0.26, y, 0.14, 0.14, 0.02) - s * 0.75;
            let chip2 = sd_box_outline(x - 0.26, y, 0.14, 0.14, 0.02) - s * 0.75;
            stick.min(chip1).min(chip2)
        }
        VectorIcon::Storage => {
            let chassis = sd_box_outline(x, y, 0.62, 0.44, 0.12) - s;
            let slot = sd_segment(x, y, -0.34, 0.16, 0.34, 0.16) - s;
            chassis.min(slot)
        }
        VectorIcon::Network => {
            let up = sd_segment(x, y, -0.26, 0.48, -0.26, -0.48)
                .min(sd_segment(x, y, -0.26, -0.48, -0.52, -0.20))
                .min(sd_segment(x, y, -0.26, -0.48, 0.0, -0.20))
                - s;
            let down = sd_segment(x, y, 0.28, -0.48, 0.28, 0.48)
                .min(sd_segment(x, y, 0.28, 0.48, 0.02, 0.20))
                .min(sd_segment(x, y, 0.28, 0.48, 0.54, 0.20))
                - s;
            up.min(down)
        }
        VectorIcon::Gpu => {
            let card = sd_box_outline(x, y, 0.68, 0.42, 0.10) - s;
            let fan1 = (((x + 0.24).powi(2) + y * y).sqrt() - 0.20).abs() - s * 0.85;
            let fan2 = (((x - 0.24).powi(2) + y * y).sqrt() - 0.20).abs() - s * 0.85;
            card.min(fan1).min(fan2)
        }
        VectorIcon::WeatherSun => {
            let disc = (len - 0.34).abs() - s;
            let rays = sd_segment(x.abs(), y.abs(), 0.52, 0.0, 0.76, 0.0)
                .min(sd_segment(x.abs(), y.abs(), 0.0, 0.52, 0.0, 0.76))
                .min(sd_segment(x.abs(), y.abs(), 0.38, 0.38, 0.56, 0.56))
                - s * 0.85;
            disc.min(rays)
        }
        VectorIcon::WeatherCloud => {
            let base = sd_box_outline(x, y - 0.18, 0.58, 0.24, 0.22) - s;
            let puff = (((x + 0.12).powi(2) + (y + 0.14).powi(2)).sqrt() - 0.32).abs() - s;
            base.min(puff)
        }
        VectorIcon::Notes => {
            let page = sd_box_outline(x, y, 0.52, 0.62, 0.10) - s;
            let l1 = sd_segment(x, y, -0.28, -0.22, 0.28, -0.22) - s * 0.8;
            let l2 = sd_segment(x, y, -0.28, 0.06, 0.28, 0.06) - s * 0.8;
            let l3 = sd_segment(x, y, -0.28, 0.32, 0.08, 0.32) - s * 0.8;
            page.min(l1).min(l2).min(l3)
        }
        VectorIcon::Shortcuts => {
            let k1 = sd_box_outline(x + 0.28, y + 0.24, 0.24, 0.24, 0.08) - s;
            let k2 = sd_box_outline(x - 0.28, y - 0.24, 0.24, 0.24, 0.08) - s;
            let bridge = sd_segment(x, y, -0.10, -0.10, 0.10, 0.10) - s;
            k1.min(k2).min(bridge)
        }
        VectorIcon::ScreenCapture => {
            let crop = sd_box_outline(x, y, 0.56, 0.56, 0.14) - s;
            let lens = (len - 0.22).abs() - s;
            crop.min(lens)
        }
        VectorIcon::KeepAwakeCup => {
            let cup = sd_box_outline(x + 0.08, y - 0.08, 0.44, 0.40, 0.14) - s;
            let handle = (((x - 0.48).powi(2) + (y - 0.04).powi(2)).sqrt() - 0.18).abs() - s;
            let steam = sd_segment(x, y, -0.12, -0.70, -0.12, -0.44)
                .min(sd_segment(x, y, 0.12, -0.70, 0.12, -0.44))
                - s * 0.8;
            cup.min(handle).min(steam)
        }
        VectorIcon::Power => {
            let ring = if y > -0.45 || x.abs() > 0.22 {
                (len - 0.54).abs() - s
            } else {
                1.0
            };
            let stem = sd_segment(x, y, 0.0, -0.72, 0.0, -0.06) - s;
            ring.min(stem)
        }
        VectorIcon::ChevronUp => {
            sd_segment(x, y, -0.46, 0.22, 0.0, -0.26).min(sd_segment(x, y, 0.0, -0.26, 0.46, 0.22))
                - s
        }
        VectorIcon::ChevronDown => {
            sd_segment(x, y, -0.46, -0.22, 0.0, 0.26).min(sd_segment(x, y, 0.0, 0.26, 0.46, -0.22))
                - s
        }
        VectorIcon::LayoutFloating => {
            let b1 = sd_box_outline(x + 0.18, y + 0.18, 0.36, 0.32, 0.08) - s;
            let b2 = sd_box_outline(x - 0.20, y - 0.20, 0.36, 0.32, 0.08) - s;
            b1.min(b2)
        }
        VectorIcon::LayoutTiling => {
            let outer = sd_box_outline(x, y, 0.62, 0.56, 0.10) - s;
            let vdiv = sd_segment(x, y, 0.0, -0.56, 0.0, 0.56) - s;
            let hdiv = sd_segment(x, y, 0.0, 0.0, 0.62, 0.0) - s;
            outer.min(vdiv).min(hdiv)
        }
        VectorIcon::ShowDesktopStrip => sd_segment(x, y, 0.0, -0.64, 0.0, 0.64) - s,
        VectorIcon::Search => {
            let lens = (((x + 0.14).powi(2) + (y + 0.14).powi(2)).sqrt() - 0.42).abs() - s;
            let handle = sd_segment(x, y, 0.18, 0.18, 0.66, 0.66) - s * 1.1;
            lens.min(handle)
        }
        VectorIcon::Calculator => {
            let body = sd_box_outline(x, y, 0.54, 0.64, 0.12) - s;
            let disp = sd_segment(x, y, -0.32, -0.34, 0.32, -0.34) - s * 0.9;
            let dot1 = ((x + 0.22).powi(2) + (y - 0.08).powi(2)).sqrt() - s * 1.05;
            let dot2 = ((x - 0.22).powi(2) + (y - 0.08).powi(2)).sqrt() - s * 1.05;
            let dot3 = ((x + 0.22).powi(2) + (y - 0.36).powi(2)).sqrt() - s * 1.05;
            let dot4 = ((x - 0.22).powi(2) + (y - 0.36).powi(2)).sqrt() - s * 1.05;
            body.min(disp).min(dot1).min(dot2).min(dot3).min(dot4)
        }
        VectorIcon::Clipboard => {
            let board = sd_box_outline(x, y - 0.08, 0.52, 0.58, 0.10) - s;
            let clip = sd_box_outline(x, y + 0.56, 0.24, 0.12, 0.05) - s * 0.85;
            board.min(clip)
        }
        VectorIcon::Wallpaper => {
            let frame = sd_box_outline(x, y, 0.66, 0.50, 0.10) - s;
            let mtn = sd_segment(x, y, -0.46, 0.32, -0.10, -0.10)
                .min(sd_segment(x, y, -0.10, -0.10, 0.16, 0.16))
                .min(sd_segment(x, y, 0.16, 0.16, 0.46, -0.18))
                - s * 0.85;
            let sun = ((x - 0.34).powi(2) + (y + 0.22).powi(2)).sqrt() - s * 1.1;
            frame.min(mtn).min(sun)
        }
        VectorIcon::Terminal => {
            let frame = sd_box_outline(x, y, 0.66, 0.52, 0.10) - s;
            let chevron = sd_segment(x, y, -0.36, -0.20, -0.10, 0.0)
                .min(sd_segment(x, y, -0.10, 0.0, -0.36, 0.20))
                - s * 0.9;
            let cursor = sd_segment(x, y, 0.04, 0.20, 0.38, 0.20) - s * 0.9;
            frame.min(chevron).min(cursor)
        }
        VectorIcon::MediaPlay => {
            sd_segment(x, y, -0.34, -0.54, 0.52, 0.0)
                .min(sd_segment(x, y, 0.52, 0.0, -0.34, 0.54))
                .min(sd_segment(x, y, -0.34, 0.54, -0.34, -0.54))
                - s
        }
        VectorIcon::MediaPause => {
            let l = sd_segment(x, y, -0.28, -0.52, -0.28, 0.52) - s * 1.15;
            let r = sd_segment(x, y, 0.28, -0.52, 0.28, 0.52) - s * 1.15;
            l.min(r)
        }
        VectorIcon::MediaPrev => {
            let bar = sd_segment(x, y, -0.50, -0.48, -0.50, 0.48) - s;
            let tri = sd_segment(x, y, 0.46, -0.46, -0.24, 0.0)
                .min(sd_segment(x, y, -0.24, 0.0, 0.46, 0.46))
                .min(sd_segment(x, y, 0.46, 0.46, 0.46, -0.46))
                - s;
            bar.min(tri)
        }
        VectorIcon::MediaNext => {
            let bar = sd_segment(x, y, 0.50, -0.48, 0.50, 0.48) - s;
            let tri = sd_segment(x, y, -0.46, -0.46, 0.24, 0.0)
                .min(sd_segment(x, y, 0.24, 0.0, -0.46, 0.46))
                .min(sd_segment(x, y, -0.46, 0.46, -0.46, -0.46))
                - s;
            bar.min(tri)
        }
        VectorIcon::Brightness => {
            let core = (len - 0.28).abs() - s;
            let rays = sd_segment(x.abs(), y.abs(), 0.48, 0.0, 0.72, 0.0)
                .min(sd_segment(x.abs(), y.abs(), 0.0, 0.48, 0.0, 0.72))
                .min(sd_segment(x.abs(), y.abs(), 0.34, 0.34, 0.52, 0.52))
                - s * 0.9;
            core.min(rays)
        }
        VectorIcon::Palette => {
            let ring = (len - 0.58).abs() - s;
            let d1 = ((x + 0.24).powi(2) + (y + 0.14).powi(2)).sqrt() - s * 1.1;
            let d2 = ((x - 0.22).powi(2) + (y + 0.16).powi(2)).sqrt() - s * 1.1;
            let d3 = ((x + 0.02).powi(2) + (y - 0.24).powi(2)).sqrt() - s * 1.1;
            ring.min(d1).min(d2).min(d3)
        }
        VectorIcon::Calendar => {
            let box_d = sd_box_outline(x, y - 0.06, 0.58, 0.52, 0.10) - s;
            let hdr = sd_segment(x, y, -0.56, -0.22, 0.56, -0.22) - s * 0.85;
            let p1 = sd_segment(x, y, -0.28, -0.68, -0.28, -0.46) - s;
            let p2 = sd_segment(x, y, 0.28, -0.68, 0.28, -0.46) - s;
            box_d.min(hdr).min(p1).min(p2)
        }
        VectorIcon::Folder => {
            let body = sd_box_outline(x, y - 0.08, 0.64, 0.44, 0.10) - s;
            let tab = sd_segment(x, y, -0.62, -0.44, -0.10, -0.44)
                .min(sd_segment(x, y, -0.10, -0.44, 0.06, -0.32))
                - s;
            body.min(tab)
        }
        VectorIcon::Copy => {
            let front = sd_box_outline(x - 0.14, y - 0.14, 0.40, 0.46, 0.08) - s;
            let back = sd_segment(x, y, -0.52, 0.26, -0.52, -0.54)
                .min(sd_segment(x, y, -0.52, -0.54, 0.24, -0.54))
                - s;
            front.min(back)
        }
        VectorIcon::Check => {
            sd_segment(x, y, -0.52, 0.04, -0.14, 0.44)
                .min(sd_segment(x, y, -0.14, 0.44, 0.56, -0.40))
                - s * 1.05
        }
        VectorIcon::Close => {
            sd_segment(x, y, -0.46, -0.46, 0.46, 0.46)
                .min(sd_segment(x, y, 0.46, -0.46, -0.46, 0.46))
                - s * 1.05
        }
        VectorIcon::Download => {
            let stem = sd_segment(x, y, 0.0, -0.56, 0.0, 0.28)
                .min(sd_segment(x, y, -0.28, 0.02, 0.0, 0.30))
                .min(sd_segment(x, y, 0.28, 0.02, 0.0, 0.30))
                - s;
            let tray = sd_segment(x, y, -0.54, 0.56, 0.54, 0.56) - s;
            stem.min(tray)
        }
        VectorIcon::Sparkles => {
            let v = sd_segment(x, y, 0.0, -0.68, 0.0, 0.68) - s;
            let h = sd_segment(x, y, -0.68, 0.0, 0.68, 0.0) - s;
            let d1 = sd_segment(x, y, -0.34, -0.34, 0.34, 0.34) - s * 0.75;
            let d2 = sd_segment(x, y, 0.34, -0.34, -0.34, 0.34) - s * 0.75;
            v.min(h).min(d1).min(d2)
        }
        VectorIcon::RobotAi => {
            let head = sd_box_outline(x, y - 0.08, 0.56, 0.44, 0.14) - s;
            let ant = sd_segment(x, y, 0.0, -0.66, 0.0, -0.38) - s;
            let e1 = ((x + 0.22).powi(2) + (y - 0.04).powi(2)).sqrt() - s * 1.1;
            let e2 = ((x - 0.22).powi(2) + (y - 0.04).powi(2)).sqrt() - s * 1.1;
            head.min(ant).min(e1).min(e2)
        }
        VectorIcon::DinoGame => {
            let head = sd_box_outline(x - 0.18, y + 0.34, 0.30, 0.20, 0.06) - s;
            let body = sd_box_outline(x + 0.08, y - 0.08, 0.36, 0.26, 0.08) - s;
            let leg1 = sd_segment(x, y, -0.18, 0.22, -0.18, 0.58) - s;
            let leg2 = sd_segment(x, y, 0.12, 0.22, 0.12, 0.58) - s;
            head.min(body).min(leg1).min(leg2)
        }
        VectorIcon::TimerClock => {
            let ring = (len - 0.56).abs() - s;
            let h1 = sd_segment(x, y, 0.0, 0.0, 0.0, -0.34) - s;
            let h2 = sd_segment(x, y, 0.0, 0.0, 0.28, 0.16) - s;
            let cap = sd_segment(x, y, -0.18, -0.72, 0.18, -0.72) - s;
            ring.min(h1).min(h2).min(cap)
        }
        VectorIcon::RecordDot => {
            let outer = (len - 0.60).abs() - s;
            let inner = len - 0.26;
            outer.min(inner)
        }
        VectorIcon::ShareNearby => {
            let r1 = (len - 0.26).abs() - s * 0.9;
            let r2 = (len - 0.56).abs() - s * 0.9;
            let arrow = sd_segment(x, y, 0.0, 0.22, 0.0, -0.64)
                .min(sd_segment(x, y, -0.22, -0.40, 0.0, -0.64))
                .min(sd_segment(x, y, 0.22, -0.40, 0.0, -0.64))
                - s;
            r1.min(r2).min(arrow)
        }
        VectorIcon::Pin => {
            let head = sd_box_outline(x, y + 0.22, 0.32, 0.22, 0.08) - s;
            let stem = sd_segment(x, y, 0.0, 0.02, 0.0, 0.62) - s;
            let bar = sd_segment(x, y, -0.42, 0.02, 0.42, 0.02) - s;
            head.min(stem).min(bar)
        }
        VectorIcon::Maximize => sd_box_outline(x, y, 0.52, 0.52, 0.10) - s,
        VectorIcon::Minimize => sd_segment(x, y, -0.52, 0.36, 0.52, 0.36) - s * 1.1,
        VectorIcon::Refresh => {
            let ring = (len - 0.52).abs() - s;
            let tip = sd_segment(x, y, 0.26, -0.56, 0.56, -0.26)
                .min(sd_segment(x, y, 0.56, -0.26, 0.24, -0.18))
                - s;
            ring.min(tip)
        }
        VectorIcon::Send => {
            let top = sd_segment(x, y, -0.58, -0.44, 0.62, 0.0) - s;
            let bot = sd_segment(x, y, -0.58, 0.44, 0.62, 0.0) - s;
            let mid = sd_segment(x, y, -0.58, -0.44, -0.28, 0.0)
                .min(sd_segment(x, y, -0.58, 0.44, -0.28, 0.0))
                - s;
            top.min(bot).min(mid)
        }
        VectorIcon::NewsFeed => {
            let frame = sd_box_outline(x, y, 0.58, 0.54, 0.10) - s;
            let l1 = sd_segment(x, y, -0.34, -0.24, 0.34, -0.24) - s * 0.9;
            let l2 = sd_segment(x, y, -0.34, 0.04, 0.34, 0.04) - s * 0.9;
            let l3 = sd_segment(x, y, -0.34, 0.30, 0.12, 0.30) - s * 0.9;
            frame.min(l1).min(l2).min(l3)
        }
        VectorIcon::DesktopIcons => {
            let b1 = sd_box_outline(x + 0.30, y + 0.30, 0.20, 0.20, 0.05) - s;
            let b2 = sd_box_outline(x - 0.30, y + 0.30, 0.20, 0.20, 0.05) - s;
            let b3 = sd_box_outline(x + 0.30, y - 0.30, 0.20, 0.20, 0.05) - s;
            let b4 = sd_box_outline(x - 0.30, y - 0.30, 0.20, 0.20, 0.05) - s;
            b1.min(b2).min(b3).min(b4)
        }
        VectorIcon::OcrText => {
            let tl = sd_segment(x, y, -0.62, -0.62, -0.34, -0.62)
                .min(sd_segment(x, y, -0.62, -0.62, -0.62, -0.34));
            let tr = sd_segment(x, y, 0.62, -0.62, 0.34, -0.62)
                .min(sd_segment(x, y, 0.62, -0.62, 0.62, -0.34));
            let bl = sd_segment(x, y, -0.62, 0.62, -0.34, 0.62)
                .min(sd_segment(x, y, -0.62, 0.62, -0.62, 0.34));
            let br = sd_segment(x, y, 0.62, 0.62, 0.34, 0.62)
                .min(sd_segment(x, y, 0.62, 0.62, 0.62, 0.34));
            let t_top = sd_segment(x, y, -0.28, -0.24, 0.28, -0.24);
            let t_stem = sd_segment(x, y, 0.0, -0.24, 0.0, 0.32);
            tl.min(tr).min(bl).min(br).min(t_top).min(t_stem) - s
        }
        VectorIcon::VisualLens => {
            let frame = sd_box_outline(x, y, 0.58, 0.58, 0.20) - s;
            let lens = (len - 0.24).abs() - s;
            let dot = ((x - 0.34).powi(2) + (y - 0.34).powi(2)).sqrt() - s * 1.15;
            frame.min(lens).min(dot)
        }
        VectorIcon::Eyedropper => {
            let body = sd_segment(x, y, -0.44, 0.44, 0.24, -0.24) - s * 1.35;
            let tip = sd_segment(x, y, -0.58, 0.58, -0.42, 0.42) - s * 0.9;
            let collar = sd_segment(x, y, 0.06, -0.42, 0.42, -0.06) - s * 1.1;
            let bulb = ((x - 0.38).powi(2) + (y + 0.38).powi(2)).sqrt() - 0.16;
            body.min(tip).min(collar).min(bulb)
        }
        VectorIcon::Fingerprint => {
            let r1 = (len - 0.16).abs() - s * 0.85;
            let r2 = (len - 0.36).abs() - s * 0.85;
            let r3 = (len - 0.56).abs() - s * 0.85;
            if y > 0.38 && x.abs() < 0.24 {
                1.0
            } else {
                r1.min(r2).min(r3)
            }
        }
        VectorIcon::LyricsNote => {
            let stem = sd_segment(x, y, 0.12, -0.54, 0.12, 0.36) - s;
            let flag = sd_segment(x, y, 0.12, -0.54, 0.52, -0.34) - s;
            let head = ((x - 0.02).powi(2) + (y - 0.38).powi(2)).sqrt() - 0.17;
            let lines = sd_segment(x, y, -0.58, -0.26, -0.14, -0.26)
                .min(sd_segment(x, y, -0.58, 0.02, -0.18, 0.02))
                - s * 0.85;
            stem.min(flag).min(head).min(lines)
        }
        VectorIcon::CatPet => {
            let head = (len - 0.44).abs() - s;
            let ear_l = sd_segment(x, y, -0.40, -0.22, -0.34, -0.62)
                .min(sd_segment(x, y, -0.34, -0.62, -0.10, -0.40))
                - s;
            let ear_r = sd_segment(x, y, 0.40, -0.22, 0.34, -0.62)
                .min(sd_segment(x, y, 0.34, -0.62, 0.10, -0.40))
                - s;
            let e1 = ((x + 0.16).powi(2) + (y + 0.02).powi(2)).sqrt() - s * 1.05;
            let e2 = ((x - 0.16).powi(2) + (y + 0.02).powi(2)).sqrt() - s * 1.05;
            head.min(ear_l).min(ear_r).min(e1).min(e2)
        }
        VectorIcon::SleepMoon => {
            let outer = (len - 0.54).abs() - s;
            let cut = ((x - 0.24).powi(2) + (y + 0.16).powi(2)).sqrt() - 0.42;
            let crescent = outer.max(-cut);
            let inner = ((x - 0.24).powi(2) + (y + 0.16).powi(2)).sqrt() - 0.42;
            crescent.min(inner.abs() - s).max(len - 0.58)
        }
        VectorIcon::Restart => {
            let arc = (len - 0.50).abs() - s;
            let head = sd_segment(x, y, -0.46, -0.22, -0.46, -0.56)
                .min(sd_segment(x, y, -0.46, -0.22, -0.14, -0.24))
                - s;
            arc.min(head)
        }
    }
}
