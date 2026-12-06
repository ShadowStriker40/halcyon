//! Built-in catalog of 14 curated studio themes plus JSON scheme file loading.

use std::collections::BTreeMap;
use std::path::Path;

use crate::color::{Oklch, Rgba8};
use crate::extractor::{ThemeError, WallpaperSeeds};
use crate::palette::HalcyonPalette;

/// Canonical identifiers of all 14 built-in curated Halcyon studio color schemes.
pub const BUILTIN_PRESET_IDS: &[&str] = &[
    "halcyon-quartz",
    "caelestia",
    "catppuccin-mocha",
    "tokyo-night",
    "rose-pine",
    "gruvbox-dark",
    "nord",
    "dracula",
    "everforest",
    "kanagawa",
    "onedark",
    "solarized-dark",
    "monochrome-obsidian",
    "cyberpunk-neon",
];

/// Returns a built-in curated palette by slug (case-insensitive), falling back to `halcyon-quartz`.
#[must_use]
pub fn builtin_preset(id: &str, dark_mode: bool) -> HalcyonPalette {
    let key = id.trim().to_ascii_lowercase();
    let (label, primary_hex, secondary_hex, tertiary_hex) = match key.as_str() {
        "caelestia" => ("Caelestia", "#B4BEFE", "#F5C2E7", "#89DCEB"),
        "catppuccin-mocha" | "catppuccin" => ("Catppuccin Mocha", "#CBA6F7", "#F5C2E7", "#94E2D5"),
        "tokyo-night" | "tokyonight" => ("Tokyo Night", "#7AA2F7", "#BB9AF7", "#7DCFFF"),
        "rose-pine" | "rosepine" => ("Rose Pine", "#EBBCBA", "#C4A7E7", "#9CCFD8"),
        "gruvbox-dark" | "gruvbox" => ("Gruvbox Dark", "#FABD2F", "#FE8019", "#8EC07C"),
        "nord" => ("Nord", "#88C0D0", "#81A1C1", "#A3BE8C"),
        "dracula" => ("Dracula", "#BD93F9", "#FF79C6", "#8BE9FD"),
        "everforest" => ("Everforest", "#A7C080", "#83C092", "#DBBC7F"),
        "kanagawa" => ("Kanagawa", "#7E9CD8", "#957FB8", "#DCA561"),
        "onedark" => ("OneDark", "#61AFEF", "#C678DD", "#98C379"),
        "solarized-dark" | "solarized" => ("Solarized Dark", "#268BD2", "#2AA198", "#B58900"),
        "monochrome-obsidian" | "monochrome" => {
            ("Monochrome Obsidian", "#D6DCE6", "#A4B0C2", "#E2E8F0")
        }
        "cyberpunk-neon" | "cyberpunk" => ("Cyberpunk Neon", "#FF4FD8", "#38BDF8", "#FACC15"),
        _ => ("Halcyon Quartz", "#7CC4FA", "#E5B567", "#6EE7B7"),
    };

    let p = Rgba8::from_hex(primary_hex)
        .map(Rgba8::to_oklch)
        .unwrap_or_else(|| Oklch::new(0.80, 0.11, 232.0));
    let s = Rgba8::from_hex(secondary_hex)
        .map(Rgba8::to_oklch)
        .unwrap_or_else(|| Oklch::new(0.79, 0.10, 75.0));
    let t = Rgba8::from_hex(tertiary_hex)
        .map(Rgba8::to_oklch)
        .unwrap_or_else(|| Oklch::new(0.80, 0.10, 165.0));

    let seeds = WallpaperSeeds {
        primary: p,
        secondary: s,
        tertiary: t,
        average_lightness: if dark_mode { 0.18 } else { 0.92 },
    };

    let mut palette = HalcyonPalette::from_seeds(label, seeds, dark_mode);
    // Keep Halcyon Quartz exact DESIGN.md brand colors on dark mode.
    if key == "halcyon-quartz" && dark_mode {
        palette.background = Rgba8::rgb(11, 14, 20);
        palette.surface = Rgba8::rgb(11, 14, 20);
        palette.surface_container_low = Rgba8::rgb(20, 25, 35);
        palette.surface_container = Rgba8::rgb(28, 35, 49);
        palette.primary = Rgba8::rgb(124, 196, 250);
        palette.primary_hover = Rgba8::rgb(163, 215, 253);
        palette.secondary = Rgba8::rgb(229, 181, 103);
        palette.on_surface = Rgba8::rgb(237, 242, 248);
        palette.on_surface_variant = Rgba8::rgb(155, 168, 189);
        palette.on_primary = Rgba8::rgb(9, 12, 18);
        palette.on_secondary = Rgba8::rgb(9, 12, 18);
        palette.outline_variant = Rgba8::rgb(42, 52, 71);
    }
    palette
}

/// Loads a Caelestia-compatible JSON scheme file (`{ "primary": "hex", ... }` or nested `colours`).
pub fn load_scheme_json(path: &Path, dark_mode: bool) -> Result<HalcyonPalette, ThemeError> {
    let raw = std::fs::read_to_string(path).map_err(|source| ThemeError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let val: serde_json::Value = serde_json::from_str(&raw).map_err(|source| ThemeError::Json {
        path: path.display().to_string(),
        source,
    })?;

    let mut flat = BTreeMap::new();
    if let Some(obj) = val.get("colours").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                flat.insert(k.clone(), s.to_string());
            }
        }
    } else if let Some(obj) = val.as_object() {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                flat.insert(k.clone(), s.to_string());
            }
        }
    }

    let seed_p = flat
        .get("primary")
        .or_else(|| flat.get("m3primary"))
        .and_then(|h| Rgba8::from_hex(h))
        .map(Rgba8::to_oklch)
        .unwrap_or_else(|| Oklch::new(0.80, 0.11, 232.0));
    let seed_s = flat
        .get("secondary")
        .or_else(|| flat.get("m3secondary"))
        .and_then(|h| Rgba8::from_hex(h))
        .map(Rgba8::to_oklch)
        .unwrap_or_else(|| Oklch::new(0.79, 0.09, seed_p.h + 32.0));
    let seed_t = flat
        .get("tertiary")
        .or_else(|| flat.get("m3tertiary"))
        .and_then(|h| Rgba8::from_hex(h))
        .map(Rgba8::to_oklch)
        .unwrap_or_else(|| Oklch::new(0.80, 0.10, seed_p.h + 150.0));

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom Scheme");

    Ok(HalcyonPalette::from_seeds(
        name,
        WallpaperSeeds {
            primary: seed_p,
            secondary: seed_s,
            tertiary: seed_t,
            average_lightness: if dark_mode { 0.18 } else { 0.92 },
        },
        dark_mode,
    ))
}
