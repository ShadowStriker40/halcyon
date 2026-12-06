//! Perceptually smooth shortest-arc OKLCH color and palette interpolation.

use crate::color::{Oklch, Rgba8};
use crate::palette::HalcyonPalette;

/// Interpolates two colors smoothly along the shortest OKLCH hue arc at `t` in `[0.0, 1.0]`.
#[must_use]
pub fn lerp_oklch_color(from: Rgba8, to: Rgba8, t: f32) -> Rgba8 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return from;
    }
    if t >= 1.0 {
        return to;
    }

    let a = from.to_oklch();
    let b = to.to_oklch();

    // Shortest signed angular delta in [-180, 180].
    let mut dh = (b.h - a.h).rem_euclid(360.0);
    if dh > 180.0 {
        dh -= 360.0;
    }

    let h = if a.c < 0.005 {
        b.h
    } else if b.c < 0.005 {
        a.h
    } else {
        (a.h + dh * t).rem_euclid(360.0)
    };

    let l = a.l + (b.l - a.l) * t;
    let c = a.c + (b.c - a.c) * t;
    let mut out = Oklch::new(l, c, h).to_rgba8_gamut_mapped();
    out.a = (f32::from(from.a) + (f32::from(to.a) - f32::from(from.a)) * t).round() as u8;
    out
}

/// Interpolates every role of two `HalcyonPalette` instances smoothly during wallpaper switches.
#[must_use]
pub fn lerp_palette(from: &HalcyonPalette, to: &HalcyonPalette, t: f32) -> HalcyonPalette {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return from.clone();
    }
    if t >= 1.0 {
        return to.clone();
    }

    let mut terminal = [Rgba8::rgb(0, 0, 0); 16];
    for (idx, slot) in terminal.iter_mut().enumerate() {
        *slot = lerp_oklch_color(from.terminal[idx], to.terminal[idx], t);
    }

    HalcyonPalette {
        name: to.name.clone(),
        dark_mode: if t < 0.5 {
            from.dark_mode
        } else {
            to.dark_mode
        },
        background: lerp_oklch_color(from.background, to.background, t),
        surface: lerp_oklch_color(from.surface, to.surface, t),
        surface_dim: lerp_oklch_color(from.surface_dim, to.surface_dim, t),
        surface_bright: lerp_oklch_color(from.surface_bright, to.surface_bright, t),
        surface_container_lowest: lerp_oklch_color(
            from.surface_container_lowest,
            to.surface_container_lowest,
            t,
        ),
        surface_container_low: lerp_oklch_color(
            from.surface_container_low,
            to.surface_container_low,
            t,
        ),
        surface_container: lerp_oklch_color(from.surface_container, to.surface_container, t),
        surface_container_high: lerp_oklch_color(
            from.surface_container_high,
            to.surface_container_high,
            t,
        ),
        surface_container_highest: lerp_oklch_color(
            from.surface_container_highest,
            to.surface_container_highest,
            t,
        ),
        on_surface: lerp_oklch_color(from.on_surface, to.on_surface, t),
        on_surface_variant: lerp_oklch_color(from.on_surface_variant, to.on_surface_variant, t),
        primary: lerp_oklch_color(from.primary, to.primary, t),
        primary_hover: lerp_oklch_color(from.primary_hover, to.primary_hover, t),
        on_primary: lerp_oklch_color(from.on_primary, to.on_primary, t),
        primary_container: lerp_oklch_color(from.primary_container, to.primary_container, t),
        on_primary_container: lerp_oklch_color(
            from.on_primary_container,
            to.on_primary_container,
            t,
        ),
        secondary: lerp_oklch_color(from.secondary, to.secondary, t),
        on_secondary: lerp_oklch_color(from.on_secondary, to.on_secondary, t),
        secondary_container: lerp_oklch_color(from.secondary_container, to.secondary_container, t),
        on_secondary_container: lerp_oklch_color(
            from.on_secondary_container,
            to.on_secondary_container,
            t,
        ),
        tertiary: lerp_oklch_color(from.tertiary, to.tertiary, t),
        on_tertiary: lerp_oklch_color(from.on_tertiary, to.on_tertiary, t),
        tertiary_container: lerp_oklch_color(from.tertiary_container, to.tertiary_container, t),
        on_tertiary_container: lerp_oklch_color(
            from.on_tertiary_container,
            to.on_tertiary_container,
            t,
        ),
        outline: lerp_oklch_color(from.outline, to.outline, t),
        outline_variant: lerp_oklch_color(from.outline_variant, to.outline_variant, t),
        specular_hairline: lerp_oklch_color(from.specular_hairline, to.specular_hairline, t),
        shadow: lerp_oklch_color(from.shadow, to.shadow, t),
        scrim: lerp_oklch_color(from.scrim, to.scrim, t),
        inverse_surface: lerp_oklch_color(from.inverse_surface, to.inverse_surface, t),
        inverse_on_surface: lerp_oklch_color(from.inverse_on_surface, to.inverse_on_surface, t),
        inverse_primary: lerp_oklch_color(from.inverse_primary, to.inverse_primary, t),
        error: lerp_oklch_color(from.error, to.error, t),
        on_error: lerp_oklch_color(from.on_error, to.on_error, t),
        error_container: lerp_oklch_color(from.error_container, to.error_container, t),
        on_error_container: lerp_oklch_color(from.on_error_container, to.on_error_container, t),
        success: lerp_oklch_color(from.success, to.success, t),
        on_success: lerp_oklch_color(from.on_success, to.on_success, t),
        warning: lerp_oklch_color(from.warning, to.warning, t),
        on_warning: lerp_oklch_color(from.on_warning, to.on_warning, t),
        terminal,
    }
}
