//! Complete 48-role Material 3 / Liquid Quartz semantic palette and 16 ANSI terminal colors.

use serde::{Deserialize, Serialize};

use crate::color::{enforce_wcag_contrast, Oklch, Rgba8};
use crate::extractor::WallpaperSeeds;

/// Complete semantic theme palette consumed by Halcyon UI, shaders, ConPTY terminal, and DWM borders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HalcyonPalette {
    pub name: String,
    pub dark_mode: bool,

    // Core surface ladder (Liquid Quartz)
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

    // Primary chroma roles
    pub primary: Rgba8,
    pub primary_hover: Rgba8,
    pub on_primary: Rgba8,
    pub primary_container: Rgba8,
    pub on_primary_container: Rgba8,

    // Secondary chroma roles
    pub secondary: Rgba8,
    pub on_secondary: Rgba8,
    pub secondary_container: Rgba8,
    pub on_secondary_container: Rgba8,

    // Tertiary chroma roles
    pub tertiary: Rgba8,
    pub on_tertiary: Rgba8,
    pub tertiary_container: Rgba8,
    pub on_tertiary_container: Rgba8,

    // Hairline outlines & shadows
    pub outline: Rgba8,
    pub outline_variant: Rgba8,
    pub specular_hairline: Rgba8,
    pub shadow: Rgba8,
    pub scrim: Rgba8,

    // Inverse surfaces (toasts / tooltips)
    pub inverse_surface: Rgba8,
    pub inverse_on_surface: Rgba8,
    pub inverse_primary: Rgba8,

    // Semantic feedback roles
    pub error: Rgba8,
    pub on_error: Rgba8,
    pub error_container: Rgba8,
    pub on_error_container: Rgba8,
    pub success: Rgba8,
    pub on_success: Rgba8,
    pub warning: Rgba8,
    pub on_warning: Rgba8,

    // 16 ANSI terminal palette slots (ConPTY developer console)
    pub terminal: [Rgba8; 16],
}

impl HalcyonPalette {
    /// Generates a full WCAG-AA-verified Liquid Quartz palette from extracted `WallpaperSeeds`.
    #[must_use]
    pub fn from_seeds(name: impl Into<String>, seeds: WallpaperSeeds, dark_mode: bool) -> Self {
        let p_h = seeds.primary.h;
        let p_c = seeds.primary.c.clamp(0.06, 0.16);
        let s_h = seeds.secondary.h;
        let s_c = seeds.secondary.c.clamp(0.05, 0.13);
        let t_h = seeds.tertiary.h;
        let t_c = seeds.tertiary.c.clamp(0.06, 0.15);

        if dark_mode {
            let surface = Oklch::new(0.155, (p_c * 0.14).min(0.022), p_h).to_rgba8_gamut_mapped();
            let surface_dim =
                Oklch::new(0.135, (p_c * 0.12).min(0.018), p_h).to_rgba8_gamut_mapped();
            let surface_bright =
                Oklch::new(0.28, (p_c * 0.16).min(0.028), p_h).to_rgba8_gamut_mapped();
            let c_lowest = Oklch::new(0.125, (p_c * 0.10).min(0.016), p_h).to_rgba8_gamut_mapped();
            let c_low = Oklch::new(0.185, (p_c * 0.15).min(0.024), p_h).to_rgba8_gamut_mapped();
            let c_mid = Oklch::new(0.215, (p_c * 0.17).min(0.028), p_h).to_rgba8_gamut_mapped();
            let c_high = Oklch::new(0.255, (p_c * 0.18).min(0.032), p_h).to_rgba8_gamut_mapped();
            let c_highest = Oklch::new(0.30, (p_c * 0.20).min(0.035), p_h).to_rgba8_gamut_mapped();

            let on_surface = enforce_wcag_contrast(
                Oklch::new(0.95, 0.01, p_h).to_rgba8_gamut_mapped(),
                c_mid,
                7.0,
            );
            let on_surface_variant = enforce_wcag_contrast(
                Oklch::new(0.75, 0.025, p_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.8,
            );

            let primary = enforce_wcag_contrast(
                Oklch::new(0.80, p_c, p_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.6,
            );
            let primary_hover =
                Oklch::new(0.86, (p_c * 0.92).max(0.05), p_h).to_rgba8_gamut_mapped();
            let on_primary = enforce_wcag_contrast(
                Oklch::new(0.14, p_c * 0.3, p_h).to_rgba8_gamut_mapped(),
                primary,
                7.0,
            );
            let primary_container =
                Oklch::new(0.32, (p_c * 0.65).min(0.10), p_h).to_rgba8_gamut_mapped();
            let on_primary_container = enforce_wcag_contrast(
                Oklch::new(0.93, p_c * 0.4, p_h).to_rgba8_gamut_mapped(),
                primary_container,
                6.0,
            );

            let secondary = enforce_wcag_contrast(
                Oklch::new(0.79, s_c, s_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.6,
            );
            let on_secondary = enforce_wcag_contrast(
                Oklch::new(0.14, s_c * 0.25, s_h).to_rgba8_gamut_mapped(),
                secondary,
                7.0,
            );
            let secondary_container =
                Oklch::new(0.30, (s_c * 0.55).min(0.09), s_h).to_rgba8_gamut_mapped();
            let on_secondary_container = enforce_wcag_contrast(
                Oklch::new(0.92, s_c * 0.35, s_h).to_rgba8_gamut_mapped(),
                secondary_container,
                6.0,
            );

            let tertiary = enforce_wcag_contrast(
                Oklch::new(0.80, t_c, t_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.6,
            );
            let on_tertiary = enforce_wcag_contrast(
                Oklch::new(0.14, t_c * 0.25, t_h).to_rgba8_gamut_mapped(),
                tertiary,
                7.0,
            );
            let tertiary_container =
                Oklch::new(0.31, (t_c * 0.60).min(0.09), t_h).to_rgba8_gamut_mapped();
            let on_tertiary_container = enforce_wcag_contrast(
                Oklch::new(0.93, t_c * 0.35, t_h).to_rgba8_gamut_mapped(),
                tertiary_container,
                6.0,
            );

            let error = Rgba8::rgb(248, 113, 113);
            let on_error = enforce_wcag_contrast(Rgba8::rgb(12, 10, 12), error, 6.0);
            let error_container = Rgba8::rgb(82, 24, 28);
            let on_error_container =
                enforce_wcag_contrast(Rgba8::rgb(254, 226, 226), error_container, 6.0);
            let success = Rgba8::rgb(74, 222, 128);
            let on_success = enforce_wcag_contrast(Rgba8::rgb(9, 14, 11), success, 6.0);
            let warning = Rgba8::rgb(245, 194, 107);
            let on_warning = enforce_wcag_contrast(Rgba8::rgb(14, 12, 8), warning, 6.0);

            Self {
                name: name.into(),
                dark_mode: true,
                background: surface,
                surface,
                surface_dim,
                surface_bright,
                surface_container_lowest: c_lowest,
                surface_container_low: c_low,
                surface_container: c_mid,
                surface_container_high: c_high,
                surface_container_highest: c_highest,
                on_surface,
                on_surface_variant,
                primary,
                primary_hover,
                on_primary,
                primary_container,
                on_primary_container,
                secondary,
                on_secondary,
                secondary_container,
                on_secondary_container,
                tertiary,
                on_tertiary,
                tertiary_container,
                on_tertiary_container,
                outline: Oklch::new(0.55, 0.025, p_h).to_rgba8_gamut_mapped(),
                outline_variant: Oklch::new(0.32, 0.022, p_h).to_rgba8_gamut_mapped(),
                specular_hairline: Rgba8::rgba(255, 255, 255, 22),
                shadow: Rgba8::rgba(0, 0, 0, 140),
                scrim: Rgba8::rgba(4, 6, 10, 165),
                inverse_surface: Rgba8::rgb(235, 240, 247),
                inverse_on_surface: Rgba8::rgb(16, 20, 28),
                inverse_primary: Oklch::new(0.48, p_c, p_h).to_rgba8_gamut_mapped(),
                error,
                on_error,
                error_container,
                on_error_container,
                success,
                on_success,
                warning,
                on_warning,
                terminal: generate_ansi16(p_h, true),
            }
        } else {
            let surface = Oklch::new(0.965, (p_c * 0.08).min(0.012), p_h).to_rgba8_gamut_mapped();
            let surface_dim =
                Oklch::new(0.91, (p_c * 0.09).min(0.015), p_h).to_rgba8_gamut_mapped();
            let surface_bright = Oklch::new(0.985, 0.005, p_h).to_rgba8_gamut_mapped();
            let c_lowest = Rgba8::rgb(255, 255, 255);
            let c_low = Oklch::new(0.945, 0.010, p_h).to_rgba8_gamut_mapped();
            let c_mid = Oklch::new(0.925, 0.014, p_h).to_rgba8_gamut_mapped();
            let c_high = Oklch::new(0.895, 0.018, p_h).to_rgba8_gamut_mapped();
            let c_highest = Oklch::new(0.865, 0.022, p_h).to_rgba8_gamut_mapped();

            let on_surface = enforce_wcag_contrast(
                Oklch::new(0.18, 0.018, p_h).to_rgba8_gamut_mapped(),
                c_mid,
                8.0,
            );
            let on_surface_variant = enforce_wcag_contrast(
                Oklch::new(0.38, 0.022, p_h).to_rgba8_gamut_mapped(),
                c_mid,
                5.0,
            );

            let primary = enforce_wcag_contrast(
                Oklch::new(0.46, p_c, p_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.8,
            );
            let primary_hover = Oklch::new(0.40, p_c, p_h).to_rgba8_gamut_mapped();
            let on_primary = enforce_wcag_contrast(Rgba8::rgb(252, 253, 255), primary, 5.0);
            let primary_container =
                Oklch::new(0.86, (p_c * 0.45).min(0.08), p_h).to_rgba8_gamut_mapped();
            let on_primary_container = enforce_wcag_contrast(
                Oklch::new(0.20, p_c * 0.4, p_h).to_rgba8_gamut_mapped(),
                primary_container,
                6.0,
            );

            let secondary = enforce_wcag_contrast(
                Oklch::new(0.48, s_c, s_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.8,
            );
            let on_secondary = enforce_wcag_contrast(Rgba8::rgb(252, 253, 255), secondary, 5.0);
            let secondary_container =
                Oklch::new(0.87, (s_c * 0.42).min(0.07), s_h).to_rgba8_gamut_mapped();
            let on_secondary_container = enforce_wcag_contrast(
                Oklch::new(0.22, s_c * 0.35, s_h).to_rgba8_gamut_mapped(),
                secondary_container,
                6.0,
            );

            let tertiary = enforce_wcag_contrast(
                Oklch::new(0.47, t_c, t_h).to_rgba8_gamut_mapped(),
                c_mid,
                4.8,
            );
            let on_tertiary = enforce_wcag_contrast(Rgba8::rgb(252, 253, 255), tertiary, 5.0);
            let tertiary_container =
                Oklch::new(0.87, (t_c * 0.45).min(0.08), t_h).to_rgba8_gamut_mapped();
            let on_tertiary_container = enforce_wcag_contrast(
                Oklch::new(0.22, t_c * 0.35, t_h).to_rgba8_gamut_mapped(),
                tertiary_container,
                6.0,
            );

            let error = Rgba8::rgb(185, 28, 28);
            let on_error = Rgba8::rgb(255, 255, 255);
            let error_container = Rgba8::rgb(254, 226, 226);
            let on_error_container = Rgba8::rgb(127, 29, 29);
            let success = Rgba8::rgb(21, 128, 61);
            let on_success = Rgba8::rgb(255, 255, 255);
            let warning = Rgba8::rgb(161, 98, 7);
            let on_warning = Rgba8::rgb(255, 255, 255);

            Self {
                name: name.into(),
                dark_mode: false,
                background: surface,
                surface,
                surface_dim,
                surface_bright,
                surface_container_lowest: c_lowest,
                surface_container_low: c_low,
                surface_container: c_mid,
                surface_container_high: c_high,
                surface_container_highest: c_highest,
                on_surface,
                on_surface_variant,
                primary,
                primary_hover,
                on_primary,
                primary_container,
                on_primary_container,
                secondary,
                on_secondary,
                secondary_container,
                on_secondary_container,
                tertiary,
                on_tertiary,
                tertiary_container,
                on_tertiary_container,
                outline: Oklch::new(0.58, 0.02, p_h).to_rgba8_gamut_mapped(),
                outline_variant: Oklch::new(0.78, 0.018, p_h).to_rgba8_gamut_mapped(),
                specular_hairline: Rgba8::rgba(255, 255, 255, 160),
                shadow: Rgba8::rgba(10, 15, 28, 45),
                scrim: Rgba8::rgba(10, 14, 22, 110),
                inverse_surface: Rgba8::rgb(20, 25, 35),
                inverse_on_surface: Rgba8::rgb(237, 242, 248),
                inverse_primary: Oklch::new(0.80, p_c, p_h).to_rgba8_gamut_mapped(),
                error,
                on_error,
                error_container,
                on_error_container,
                success,
                on_success,
                warning,
                on_warning,
                terminal: generate_ansi16(p_h, false),
            }
        }
    }
}

fn generate_ansi16(accent_hue: f32, dark_mode: bool) -> [Rgba8; 16] {
    let base_l = if dark_mode { 0.74 } else { 0.46 };
    let bright_l = if dark_mode { 0.84 } else { 0.38 };
    let c = 0.13;
    let shift = ((accent_hue - 220.0) * 0.08).clamp(-10.0, 10.0);

    let bg_black = if dark_mode {
        Rgba8::rgb(22, 26, 36)
    } else {
        Rgba8::rgb(32, 38, 48)
    };
    let fg_white = if dark_mode {
        Rgba8::rgb(226, 232, 240)
    } else {
        Rgba8::rgb(241, 245, 249)
    };

    [
        bg_black,
        Oklch::new(base_l, c, 24.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(base_l, c, 145.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(base_l, c, 85.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(base_l, c, 245.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(base_l, c, 315.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(base_l, c, 198.0 + shift).to_rgba8_gamut_mapped(),
        fg_white,
        Rgba8::rgb(82, 92, 112),
        Oklch::new(bright_l, c + 0.02, 24.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(bright_l, c + 0.02, 145.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(bright_l, c + 0.02, 85.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(bright_l, c + 0.02, 245.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(bright_l, c + 0.02, 315.0 + shift).to_rgba8_gamut_mapped(),
        Oklch::new(bright_l, c + 0.02, 198.0 + shift).to_rgba8_gamut_mapped(),
        Rgba8::rgb(248, 250, 252),
    ]
}
