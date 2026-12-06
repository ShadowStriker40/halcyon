---
title: "halcyon-theme API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-theme
files: 6
loc: 1243
---

# `halcyon-theme` — Public API & Symbol Card

> Pure-Rust OKLCH perceptual color math, wallpaper seed extraction, WCAG AA contrast enforcement, and 14 studio themes for Halcyon
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `image`, `serde`, `serde_json`, `thiserror`
> **Size:** 6 files, 1243 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-theme/src/color.rs` (298 LOC)
```rust
// L8
pub struct Rgba8 {
  pub r: u8,
  pub g: u8,
  pub b: u8,
  pub a: u8,
}
// L18
pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
  Self { r, g, b, a: 255 }
}
// L24
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
  Self { r, g, b, a }
}
// L30
pub fn from_hex(hex: &str) -> Option<Self>
// L52
pub fn to_hex(self) -> String
// L58
pub fn to_f32_array(self) -> [f32; 4]
// L69
pub const fn to_win32_colorref(self) -> u32 {
  (self.b as u32) << 16 | (self.g as u32) << 8 | (self.r as u32)
}
// L75
pub fn to_oklch(self) -> Oklch
// L82
pub fn relative_luminance(self) -> f32
// L91
pub fn contrast_ratio(self, other: Self) -> f32
// L101
pub struct Oklab {
  pub l: f32,
  pub a: f32,
  pub b: f32,
}
// L110
pub fn from_rgba8(c: Rgba8) -> Self
// L132
pub fn to_rgba8(self) -> Rgba8
// L154
pub fn to_oklch(self) -> Oklch
// L166
pub struct Oklch {
  pub l: f32,
  pub c: f32,
  pub h: f32,
}
// L175
pub fn new(l: f32, c: f32, h: f32) -> Self
// L185
pub fn to_oklab(self) -> Oklab
// L196
pub fn to_rgba8_gamut_mapped(self) -> Rgba8
// L226
pub fn enforce_wcag_contrast(fg: Rgba8, bg: Rgba8, min_ratio: f32) -> Rgba8
```

### `crates/halcyon-theme/src/extractor.rs` (197 LOC)
```rust
// L12
pub enum ThemeError {
  ImageLoad {
  path: String,
  source: image::ImageError,
  },
  Io {
  path: String,
  source: std::io::Error,
  },
  Json {
  path: String,
  source: serde_json::Error,
  },
}
// L37
pub struct WallpaperSeeds {
  pub primary: Oklch,
  pub secondary: Oklch,
  pub tertiary: Oklch,
  pub average_lightness: f32,
}
// L45
pub fn extract_seeds_from_file(path: &Path) -> Result<WallpaperSeeds, ThemeError>
// L55
pub fn extract_seeds_from_image(img: &RgbaImage) -> WallpaperSeeds
```

### `crates/halcyon-theme/src/lerp.rs` (135 LOC)
```rust
// L8
pub fn lerp_oklch_color(from: Rgba8, to: Rgba8, t: f32) -> Rgba8
// L43
pub fn lerp_palette(from: &HalcyonPalette, to: &HalcyonPalette, t: f32) -> HalcyonPalette
```

### `crates/halcyon-theme/src/lib.rs` (89 LOC)
```rust
// L6
pub mod color;
// L7
pub mod extractor;
// L8
pub mod lerp;
// L9
pub mod palette;
// L10
pub mod presets;
```

### `crates/halcyon-theme/src/palette.rs` (376 LOC)
```rust
// L10
pub struct HalcyonPalette {
  pub name: String,
  pub dark_mode: bool,
  pub background: Rgba8,
  pub surface: Rgba8,
  pub surface_dim: Rgba8,
  pub surface_bright: Rgba8,
  pub surface_container_lowest: Rgba8,
  pub surface_container_low: Rgba8,
  pub surface_container: Rgba8,
  pub surface_container_high: Rgba8,
  pub surface_container_highest: Rgba8,
  pub on_surface: Rgba8,
  pub on_surface_variant: Rgba8,
  pub primary: Rgba8,
  pub primary_hover: Rgba8,
  pub on_primary: Rgba8,
  pub primary_container: Rgba8,
  pub on_primary_container: Rgba8,
  pub secondary: Rgba8,
  pub on_secondary: Rgba8,
  pub secondary_container: Rgba8,
  pub on_secondary_container: Rgba8,
  pub tertiary: Rgba8,
  pub on_tertiary: Rgba8,
  // ... }
// L75
pub fn from_seeds(name: impl Into<String>, seeds: WallpaperSeeds, dark_mode: bool) -> Self
```

### `crates/halcyon-theme/src/presets.rs` (148 LOC)
```rust
// L11
pub const BUILTIN_PRESET_IDS: &[&str] = &[
// L30
pub fn builtin_preset(id: &str, dark_mode: bool) -> HalcyonPalette
// L88
pub fn load_scheme_json(path: &Path, dark_mode: bool) -> Result<HalcyonPalette, ThemeError>
```
