//! `halcyon-theme` — Pure-Rust OKLCH perceptual color engine, dynamic wallpaper seed
//! extraction, WCAG AA contrast enforcer, 14 curated studio schemes, and smooth transitions.

#![deny(unsafe_code)]

pub mod color;
pub mod extractor;
pub mod lerp;
pub mod palette;
pub mod presets;

pub use color::{enforce_wcag_contrast, Oklab, Oklch, Rgba8};
pub use extractor::{
    extract_seeds_from_file, extract_seeds_from_image, ThemeError, WallpaperSeeds,
};
pub use lerp::{lerp_oklch_color, lerp_palette};
pub use palette::HalcyonPalette;
pub use presets::{builtin_preset, load_scheme_json, BUILTIN_PRESET_IDS};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn srgb_oklch_roundtrip_is_accurate() {
        let samples = [
            Rgba8::rgb(124, 196, 250),
            Rgba8::rgb(229, 181, 103),
            Rgba8::rgb(11, 14, 20),
            Rgba8::rgb(237, 242, 248),
            Rgba8::rgb(74, 222, 128),
        ];
        for c in samples {
            let rt = c.to_oklch().to_rgba8_gamut_mapped();
            assert!((i16::from(c.r) - i16::from(rt.r)).abs() <= 2);
            assert!((i16::from(c.g) - i16::from(rt.g)).abs() <= 2);
            assert!((i16::from(c.b) - i16::from(rt.b)).abs() <= 2);
        }
    }

    #[test]
    fn all_14_builtin_presets_satisfy_wcag_aa_contrast() {
        assert_eq!(BUILTIN_PRESET_IDS.len(), 14);
        for &id in BUILTIN_PRESET_IDS {
            for dark in [true, false] {
                let p = builtin_preset(id, dark);
                assert!(
                    p.on_surface.contrast_ratio(p.surface_container) >= 4.5,
                    "{id} (dark={dark}) failed on_surface contrast"
                );
                assert!(
                    p.on_primary.contrast_ratio(p.primary) >= 4.5,
                    "{id} (dark={dark}) failed on_primary contrast"
                );
                assert!(
                    p.on_secondary.contrast_ratio(p.secondary) >= 4.5,
                    "{id} (dark={dark}) failed on_secondary contrast"
                );
            }
        }
    }

    #[test]
    fn wallpaper_extractor_identifies_forest_green_chroma() {
        let img = RgbaImage::from_pixel(64, 64, Rgba([38, 122, 78, 255]));
        let seeds = extract_seeds_from_image(&img);
        assert!(
            (120.0..=180.0).contains(&seeds.primary.h),
            "expected green hue, got {}",
            seeds.primary.h
        );
        let pal = HalcyonPalette::from_seeds("Forest", seeds, true);
        assert!(pal.on_surface.contrast_ratio(pal.surface_container) >= 4.5);
    }

    #[test]
    fn palette_lerp_endpoints_and_midpoint_behave_smoothly() {
        let a = builtin_preset("halcyon-quartz", true);
        let b = builtin_preset("gruvbox-dark", true);
        assert_eq!(lerp_palette(&a, &b, 0.0), a);
        assert_eq!(lerp_palette(&a, &b, 1.0), b);
        let mid = lerp_palette(&a, &b, 0.5);
        assert_ne!(mid.primary, a.primary);
        assert_ne!(mid.primary, b.primary);
    }
}
