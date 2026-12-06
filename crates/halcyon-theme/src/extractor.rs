//! Fast perceptual wallpaper seed color extraction in OKLab/OKLCH space.

use std::path::Path;

use image::{imageops::FilterType, RgbaImage};
use thiserror::Error;

use crate::color::{Oklch, Rgba8};

/// Errors encountered while reading or decoding a wallpaper image.
#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("failed to read or decode image at {path}: {source}")]
    ImageLoad {
        path: String,
        #[source]
        source: image::ImageError,
    },

    #[error("failed to read scheme file {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse scheme JSON at {path}: {source}")]
    Json {
        path: String,
        #[source]
        source: serde_json::Error,
    },
}

/// Extracted dominant wallpaper seed hues ready for Material 3 / Liquid Quartz expansion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallpaperSeeds {
    pub primary: Oklch,
    pub secondary: Oklch,
    pub tertiary: Oklch,
    pub average_lightness: f32,
}

/// Loads an image file and extracts dominant wallpaper chroma seeds in `< 15ms`.
pub fn extract_seeds_from_file(path: &Path) -> Result<WallpaperSeeds, ThemeError> {
    let img = image::open(path).map_err(|source| ThemeError::ImageLoad {
        path: path.display().to_string(),
        source,
    })?;
    Ok(extract_seeds_from_image(&img.to_rgba8()))
}

/// Extracts dominant primary, secondary, and tertiary OKLCH seeds from an RGBA image.
#[must_use]
pub fn extract_seeds_from_image(img: &RgbaImage) -> WallpaperSeeds {
    // Downsample to 96x96 max for deterministic sub-10ms extraction regardless of 4K/8K input.
    let small = if img.width() > 96 || img.height() > 96 {
        image::imageops::resize(img, 96, 96, FilterType::Triangle)
    } else {
        img.clone()
    };

    // 36 hue buckets (10 degrees each) storing weighted sums of (L, C, count).
    let mut bucket_count = [0_u32; 36];
    let mut bucket_l = [0.0_f32; 36];
    let mut bucket_c = [0.0_f32; 36];
    let mut bucket_sin = [0.0_f32; 36];
    let mut bucket_cos = [0.0_f32; 36];

    let mut total_pixels = 0_u32;
    let mut total_l = 0.0_f32;

    for pixel in small.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        let lch = Rgba8::rgb(r, g, b).to_oklch();
        total_pixels += 1;
        total_l += lch.l;

        // Ignore near-black, blown-out white, and completely desaturated pixels when picking chroma seed.
        if lch.c < 0.025 || lch.l < 0.08 || lch.l > 0.95 {
            continue;
        }
        let idx = ((lch.h / 10.0).floor() as usize) % 36;
        let rad = lch.h.to_radians();
        bucket_count[idx] += 1;
        bucket_l[idx] += lch.l;
        bucket_c[idx] += lch.c;
        bucket_sin[idx] += rad.sin();
        bucket_cos[idx] += rad.cos();
    }

    let avg_l = if total_pixels > 0 {
        total_l / total_pixels as f32
    } else {
        0.25
    };

    // Score each hue bucket by population * chroma preference.
    let mut scored: Vec<(usize, f32)> = (0..36)
        .filter(|&i| bucket_count[i] > 0)
        .map(|i| {
            let cnt = bucket_count[i] as f32;
            let mean_c = bucket_c[i] / cnt;
            let score = cnt.powf(0.75) * (0.15 + mean_c * 4.5);
            (i, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));

    let primary = scored
        .first()
        .map(|&(idx, _)| {
            bucket_mean_oklch(
                idx,
                &bucket_count,
                &bucket_l,
                &bucket_c,
                &bucket_sin,
                &bucket_cos,
            )
        })
        .unwrap_or_else(|| Oklch::new(0.78, 0.11, 232.0)); // Halcyon Celeste fallback

    // Pick secondary from a distinct hue bucket >= 35 deg away, or synthesize harmonious +32 deg shift.
    let secondary = scored
        .iter()
        .skip(1)
        .map(|&(idx, _)| {
            bucket_mean_oklch(
                idx,
                &bucket_count,
                &bucket_l,
                &bucket_c,
                &bucket_sin,
                &bucket_cos,
            )
        })
        .find(|cand| angular_distance(cand.h, primary.h) >= 35.0)
        .unwrap_or_else(|| Oklch::new(primary.l, (primary.c * 0.72).max(0.05), primary.h + 32.0));

    let tertiary = scored
        .iter()
        .skip(1)
        .map(|&(idx, _)| {
            bucket_mean_oklch(
                idx,
                &bucket_count,
                &bucket_l,
                &bucket_c,
                &bucket_sin,
                &bucket_cos,
            )
        })
        .find(|cand| {
            angular_distance(cand.h, primary.h) >= 70.0
                && angular_distance(cand.h, secondary.h) >= 40.0
        })
        .unwrap_or_else(|| {
            Oklch::new(0.76, (primary.c * 0.9).clamp(0.07, 0.16), primary.h + 150.0)
        });

    WallpaperSeeds {
        primary,
        secondary,
        tertiary,
        average_lightness: avg_l,
    }
}

fn bucket_mean_oklch(
    idx: usize,
    counts: &[u32; 36],
    sum_l: &[f32; 36],
    sum_c: &[f32; 36],
    sum_sin: &[f32; 36],
    sum_cos: &[f32; 36],
) -> Oklch {
    let n = counts[idx].max(1) as f32;
    let h = sum_sin[idx]
        .atan2(sum_cos[idx])
        .to_degrees()
        .rem_euclid(360.0);
    Oklch::new(sum_l[idx] / n, sum_c[idx] / n, h)
}

fn angular_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    if d > 180.0 {
        360.0 - d
    } else {
        d
    }
}
