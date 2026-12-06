//! Pure-Rust shelf-packed RGBA8 Sprite & Native Win32 App Icon Atlas (`1024x1024` = 4 MB VRAM).
//!
//! Feeds Mode `3.0` quads inside `ui_primitives.wgsl` for:
//! - Full-color native Windows `.exe`/`.lnk`/`HWND` icons (Dock, Command Launcher, `Win+Tab` Overview)
//! - Bundled PNG game sprites (`assets/sprites/dino/*.png` for Dino & Kurukuru Runner)
//! - Future Wave 5 Shimeji sprites & album art thumbnails.

use std::collections::HashMap;
use std::path::Path;

use image::imageops::FilterType;

/// Default RGBA8 sprite atlas width/height (`2048x2048` * 4 bytes = 16 MB VRAM).
pub const SPRITE_ATLAS_DIM: u32 = 2048;

const MAX_SPRITE_EDGE: u32 = 128;

#[derive(Debug, Clone, Copy)]
struct PackedSlot {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    uv: [f32; 4],
}

/// Shelf-packed CPU-backed RGBA8 atlas uploaded lazily to DX12 VRAM only when dirty.
pub struct SpriteAtlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    shelf_x: u32,
    shelf_y: u32,
    shelf_h: u32,
    dirty: bool,
    entries: HashMap<String, PackedSlot>,
}

impl Default for SpriteAtlas {
    fn default() -> Self {
        Self::new()
    }
}

impl SpriteAtlas {
    /// Creates an empty `1024x1024` RGBA8 sprite atlas with a 2x2 opaque white sentinel at `(0,0)`.
    #[must_use]
    pub fn new() -> Self {
        let mut pixels = vec![0u8; (SPRITE_ATLAS_DIM * SPRITE_ATLAS_DIM * 4) as usize];
        for y in 0..2u32 {
            for x in 0..2u32 {
                let idx = ((y * SPRITE_ATLAS_DIM + x) * 4) as usize;
                pixels[idx] = 255;
                pixels[idx + 1] = 255;
                pixels[idx + 2] = 255;
                pixels[idx + 3] = 255;
            }
        }
        Self {
            width: SPRITE_ATLAS_DIM,
            height: SPRITE_ATLAS_DIM,
            pixels,
            shelf_x: 4,
            shelf_y: 1,
            shelf_h: 4,
            dirty: true,
            entries: HashMap::new(),
        }
    }

    /// Returns `(width, height)` of the atlas texture.
    #[must_use]
    pub const fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Raw straight-RGBA8 texel buffer for `wgpu::Queue::write_texture`.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns `true` when new icons/sprites were packed since the last GPU upload.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Clears the dirty flag after GPU upload completes.
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Number of packed icon/sprite keys currently stored in the atlas.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no sprites or app icons have been packed yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` if `key` is already packed.
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Looks up normalized `[u0, v0, u1, v1]` UV rect for `key`.
    #[must_use]
    pub fn uv_for(&self, key: &str) -> Option<[f32; 4]> {
        self.entries.get(key).map(|s| s.uv)
    }

    /// Updates a fixed-size dynamic slot (such as `"picker:loupe"`, `"lock:avatar"`, or
    /// `"desktop:depth_fg"`) in-place without consuming new shelf space when dimensions match.
    pub fn upsert_dynamic_rgba(
        &mut self,
        key: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<[f32; 4]> {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return None;
        }
        let (final_w, final_h, owned_buf);
        let src_bytes: &[u8] = if width > MAX_SPRITE_EDGE || height > MAX_SPRITE_EDGE {
            let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
            let scale =
                (MAX_SPRITE_EDGE as f32 / width as f32).min(MAX_SPRITE_EDGE as f32 / height as f32);
            final_w = ((width as f32 * scale).round() as u32).clamp(1, MAX_SPRITE_EDGE);
            final_h = ((height as f32 * scale).round() as u32).clamp(1, MAX_SPRITE_EDGE);
            let resized = image::imageops::resize(&img, final_w, final_h, FilterType::Triangle);
            owned_buf = resized.into_raw();
            &owned_buf
        } else {
            final_w = width;
            final_h = height;
            rgba
        };

        if let Some(&slot) = self.entries.get(key) {
            if slot.w == final_w && slot.h == final_h {
                for row in 0..final_h {
                    let dst_off = (((slot.y + row) * self.width + slot.x) * 4) as usize;
                    let src_off = ((row * final_w) * 4) as usize;
                    let row_bytes = (final_w * 4) as usize;
                    self.pixels[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&src_bytes[src_off..src_off + row_bytes]);
                }
                self.dirty = true;
                return Some(slot.uv);
            }
        }
        self.entries.remove(key);
        self.insert_rgba(key, final_w, final_h, src_bytes)
    }

    /// Packs a raw straight-RGBA8 bitmap under `key`, downscaling cleanly if larger than `128px`.
    pub fn insert_rgba(
        &mut self,
        key: impl Into<String>,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<[f32; 4]> {
        let key_str = key.into();
        if let Some(&existing) = self.entries.get(&key_str) {
            return Some(existing.uv);
        }
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return None;
        }

        let (final_w, final_h, owned_buf);
        let src_bytes: &[u8] = if width > MAX_SPRITE_EDGE || height > MAX_SPRITE_EDGE {
            let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
            let scale =
                (MAX_SPRITE_EDGE as f32 / width as f32).min(MAX_SPRITE_EDGE as f32 / height as f32);
            final_w = ((width as f32 * scale).round() as u32).clamp(1, MAX_SPRITE_EDGE);
            final_h = ((height as f32 * scale).round() as u32).clamp(1, MAX_SPRITE_EDGE);
            let resized = image::imageops::resize(&img, final_w, final_h, FilterType::Triangle);
            owned_buf = resized.into_raw();
            &owned_buf
        } else {
            final_w = width;
            final_h = height;
            rgba
        };

        let pad = 1u32;
        if self.shelf_x + final_w + pad >= self.width {
            self.shelf_x = 1;
            self.shelf_y = self.shelf_y.saturating_add(self.shelf_h + pad);
            self.shelf_h = 0;
        }
        if self.shelf_y + final_h + pad >= self.height {
            return None;
        }

        let ox = self.shelf_x;
        let oy = self.shelf_y;
        for row in 0..final_h {
            let dst_off = (((oy + row) * self.width + ox) * 4) as usize;
            let src_off = ((row * final_w) * 4) as usize;
            let row_bytes = (final_w * 4) as usize;
            self.pixels[dst_off..dst_off + row_bytes]
                .copy_from_slice(&src_bytes[src_off..src_off + row_bytes]);
        }

        self.shelf_x += final_w + pad;
        self.shelf_h = self.shelf_h.max(final_h);
        self.dirty = true;

        let uv = [
            ox as f32 / self.width as f32,
            oy as f32 / self.height as f32,
            (ox + final_w) as f32 / self.width as f32,
            (oy + final_h) as f32 / self.height as f32,
        ];
        self.entries.insert(
            key_str,
            PackedSlot {
                x: ox,
                y: oy,
                w: final_w,
                h: final_h,
                uv,
            },
        );
        Some(uv)
    }

    /// Decodes a PNG/JPEG/WebP image file and packs it under `key`.
    pub fn load_png_file(&mut self, key: impl Into<String>, path: &Path) -> Option<[f32; 4]> {
        let img = image::open(path).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        self.insert_rgba(key, w, h, img.as_raw())
    }

    /// Loads bundled Shimeji Cat sprites (`shime1.png`..`shime46.png`) from `assets/sprites/shimeji/`.
    pub fn load_shimeji_sprites(&mut self, shimeji_dir: &Path) -> usize {
        let mut loaded = 0usize;
        for idx in 1..=46u32 {
            let file = shimeji_dir.join(format!("shime{idx}.png"));
            if file.is_file()
                && self
                    .load_png_file(format!("shimeji:shime{idx}"), &file)
                    .is_some()
            {
                loaded += 1;
            }
        }
        loaded
    }

    /// Loads bundled Dino & Kurukuru runner sprites from `assets/sprites/dino/` into `"dino:<stem>"` keys.
    pub fn load_dino_sprites(&mut self, dino_dir: &Path) -> usize {
        let stems = [
            "dino_stand",
            "dino_run1",
            "dino_run2",
            "dino_duck1",
            "dino_duck2",
            "dino_crash",
            "kurukuru_stand",
            "kurukuru_run1",
            "kurukuru_run2",
            "kurukuru_duck1",
            "kurukuru_duck2",
            "cactus_small",
            "cactus_large",
            "bird_1",
            "bird_2",
            "dino_cloud",
        ];
        let mut loaded = 0usize;
        for stem in stems {
            let file = dino_dir.join(format!("{stem}.png"));
            if file.is_file() && self.load_png_file(format!("dino:{stem}"), &file).is_some() {
                loaded += 1;
            }
        }
        loaded
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn packs_rgba_icons_and_deduplicates_keys() {
        let mut atlas = SpriteAtlas::new();
        let icon = vec![200u8; 32 * 32 * 4];
        let uv1 = atlas.insert_rgba("app:code", 32, 32, &icon).unwrap();
        let uv2 = atlas.insert_rgba("app:code", 32, 32, &icon).unwrap();
        assert_eq!(uv1, uv2);
        assert!(uv1[2] > uv1[0] && uv1[3] > uv1[1]);
        assert_eq!(atlas.len(), 1);
    }
}
