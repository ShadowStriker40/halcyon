//! Exact sRGB <-> Linear RGB <-> OKLab <-> OKLCH color space math and WCAG 2.1 contrast solver.

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// 8-bit sRGB color with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    /// Creates an opaque sRGB color.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an sRGB color with explicit alpha.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Parses `#RRGGBB`, `RRGGBB`, or `#RRGGBBAA` hex notation.
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::rgba(r, g, b, a))
            }
            _ => None,
        }
    }

    /// Formats as `#RRGGBB` uppercase hex.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Converts to premultiplied linear-ready float RGBA `[0.0..=1.0]` for GPU uniforms.
    #[must_use]
    pub fn to_f32_array(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// Converts to Windows `COLORREF` (`0x00BBGGRR`) for `DWMWA_BORDER_COLOR`.
    #[must_use]
    pub const fn to_win32_colorref(self) -> u32 {
        (self.b as u32) << 16 | (self.g as u32) << 8 | (self.r as u32)
    }

    /// Converts to perceptual OKLCH space.
    #[must_use]
    pub fn to_oklch(self) -> Oklch {
        let lab = Oklab::from_rgba8(self);
        lab.to_oklch()
    }

    /// Computes WCAG 2.1 relative luminance in `[0.0, 1.0]`.
    #[must_use]
    pub fn relative_luminance(self) -> f32 {
        let r = srgb_channel_to_linear(f32::from(self.r) / 255.0);
        let g = srgb_channel_to_linear(f32::from(self.g) / 255.0);
        let b = srgb_channel_to_linear(f32::from(self.b) / 255.0);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Computes WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

/// Perceptual OKLab coordinates (`L` in `[0, 1]`, `a` and `b` around `[-0.4, 0.4]`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

impl Oklab {
    /// Converts `Rgba8` to `Oklab` using Björn Ottosson's exact matrix coefficients.
    #[must_use]
    pub fn from_rgba8(c: Rgba8) -> Self {
        let r = srgb_channel_to_linear(f32::from(c.r) / 255.0);
        let g = srgb_channel_to_linear(f32::from(c.g) / 255.0);
        let b = srgb_channel_to_linear(f32::from(c.b) / 255.0);

        let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
        let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
        let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        Self {
            l: 0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
            a: 1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
            b: 0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
        }
    }

    /// Converts `Oklab` back to clamped opaque `Rgba8`.
    #[must_use]
    pub fn to_rgba8(self) -> Rgba8 {
        let l_ = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m_ = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s_ = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;

        let l = l_ * l_ * l_;
        let m = m_ * m_ * m_;
        let s = s_ * s_ * s_;

        let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
        let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
        let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;

        Rgba8::rgb(
            linear_to_srgb_u8(r),
            linear_to_srgb_u8(g),
            linear_to_srgb_u8(b),
        )
    }

    /// Converts Cartesian `Oklab` to cylindrical `Oklch`.
    #[must_use]
    pub fn to_oklch(self) -> Oklch {
        let c = (self.a * self.a + self.b * self.b).sqrt();
        let mut h = self.b.atan2(self.a) * (180.0 / PI);
        if h < 0.0 {
            h += 360.0;
        }
        Oklch { l: self.l, c, h }
    }
}

/// Cylindrical perceptual color (`l`: `[0, 1]`, `c`: `[0, ~0.37]`, `h`: degrees `[0, 360)`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl Oklch {
    /// Creates an `Oklch` color with normalized hue in `[0, 360)`.
    #[must_use]
    pub fn new(l: f32, c: f32, h: f32) -> Self {
        Self {
            l: l.clamp(0.0, 1.0),
            c: c.max(0.0),
            h: h.rem_euclid(360.0),
        }
    }

    /// Converts to `Oklab`.
    #[must_use]
    pub fn to_oklab(self) -> Oklab {
        let rad = self.h * (PI / 180.0);
        Oklab {
            l: self.l,
            a: self.c * rad.cos(),
            b: self.c * rad.sin(),
        }
    }

    /// Converts to sRGB `Rgba8` with smooth chroma gamut reduction if outside sRGB cube.
    #[must_use]
    pub fn to_rgba8_gamut_mapped(self) -> Rgba8 {
        if self.c <= 1e-4 {
            return Oklab {
                l: self.l,
                a: 0.0,
                b: 0.0,
            }
            .to_rgba8();
        }
        if is_in_srgb_gamut(self.to_oklab()) {
            return self.to_oklab().to_rgba8();
        }
        // Binary search maximal chroma inside sRGB at preserved perceptual lightness & hue.
        let mut lo = 0.0_f32;
        let mut hi = self.c;
        for _ in 0..12 {
            let mid = 0.5 * (lo + hi);
            let test = Oklch::new(self.l, mid, self.h).to_oklab();
            if is_in_srgb_gamut(test) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Oklch::new(self.l, lo, self.h).to_oklab().to_rgba8()
    }
}

/// Adjusts `fg` lightness along its OKLCH axis until `fg.contrast_ratio(bg) >= min_ratio`.
#[must_use]
pub fn enforce_wcag_contrast(fg: Rgba8, bg: Rgba8, min_ratio: f32) -> Rgba8 {
    if fg.contrast_ratio(bg) >= min_ratio {
        return fg;
    }

    let bg_lum = bg.relative_luminance();
    let fg_lch = fg.to_oklch();
    let lighten = bg_lum < 0.22;

    let mut lo = if lighten { fg_lch.l } else { 0.0 };
    let mut hi = if lighten { 1.0 } else { fg_lch.l };
    let mut best = if lighten {
        Rgba8::rgb(245, 248, 252)
    } else {
        Rgba8::rgb(9, 12, 18)
    };

    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        let candidate = Oklch::new(mid, fg_lch.c * 0.85, fg_lch.h).to_rgba8_gamut_mapped();
        if candidate.contrast_ratio(bg) >= min_ratio {
            best = candidate;
            if lighten {
                hi = mid;
            } else {
                lo = mid;
            }
        } else if lighten {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    best
}

fn is_in_srgb_gamut(lab: Oklab) -> bool {
    let l_ = lab.l + 0.396_337_78 * lab.a + 0.215_803_76 * lab.b;
    let m_ = lab.l - 0.105_561_346 * lab.a - 0.063_854_17 * lab.b;
    let s_ = lab.l - 0.089_484_18 * lab.a - 1.291_485_5 * lab.b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;

    let eps = 0.002;
    (-eps..=1.0 + eps).contains(&r)
        && (-eps..=1.0 + eps).contains(&g)
        && (-eps..=1.0 + eps).contains(&b)
}

fn srgb_channel_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(c: f32) -> u8 {
    let clamped = c.clamp(0.0, 1.0);
    let encoded = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}
