---
title: "02 — Motion Physics & OKLCH Dynamic Theming"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [motion, theming, architecture, rust]
---

# 02 — Motion Physics & OKLCH Dynamic Theming

Related: [[01-liquid-frame-and-shaders]], [[halcyon-config]], [[halcyon-theme]]

## 1. Four Expressive Motion Profiles
Loaded from `assets/animations/*.json` and backed by `halcyon-config::motion` + `halcyon-ui::spring`:
| Preset | Default Spatial (ms) | Fast Spatial (ms) | Default Effects (ms) | Character |
| --- | ---: | ---: | ---: | --- |
| **Buttery Silk** *(Default)* | 520 | 360 | 220 | Velvety glide with subtle `1.05` cushion overshoot |
| **Snappy Tactile** | 320 | 220 | 140 | Instantaneous crisp response, zero overshoot |
| **Spring Bouncy** | 480 | 340 | 200 | Lively physical recoil (`1.32`–`1.45` overshoot) |
| **Cinematic Glider** | 620 | 420 | 260 | Deep sweeping float tailored for ultrawide monitors |

All interactive transitions (drawer extrusions, workspace slides, dock magnification, OSD pops) use an **interruptible analytical damped harmonic oscillator (`Spring1D`)** so rapid user input reverses direction instantaneously with preserved velocity and zero teleporting. Exit durations scale to `0.65×` enter duration.

## 2. Pure-Rust OKLCH / Material 3 Palette Engine (`halcyon-theme`)
- **Color Pipeline:** `sRGB -> Linear RGB -> CIE XYZ (D65) -> OKLab -> OKLCH` (perceptually uniform lightness `L`, chroma `C`, hue `H`).
- **Wallpaper Color Extraction (`< 15ms`):** Downsamples active wallpaper frame to `128×128`, bins pixels in OKLab space, filters near-neutral dark/bright pixels, scores clusters by `population * (0.25 + chroma * 3.0)` to select dominant `primary`, harmonious `secondary` (+30°/desaturated), and complementary `tertiary` (+60°) seeds.
- **48 Semantic Roles + 16 ANSI Terminal Colors:** Generates full tonal ladders (`surface`, `surface_container_lowest`..`highest`, `primary`, `on_primary`, `primary_container`, `outline`, `outline_variant`, `error`, `success`, `warning`, plus `term0..15`).
- **WCAG AA Enforcement:** Every `(foreground, background)` pair is mathematically checked via WCAG 2.1 relative luminance and automatically tone-shifted until contrast >= `4.5:1` (text) or `3.0:1` (large/UI glyphs).
- **14 Curated Studio Schemes:** `Halcyon Quartz`, `Caelestia`, `Catppuccin Mocha`, `Tokyo Night`, `Rose Pine`, `Gruvbox Dark`, `Nord`, `Dracula`, `Everforest`, `Kanagawa`, `OneDark`, `Solarized Dark`, `Monochrome Obsidian`, `Cyberpunk Neon`.
- **Smooth Transitions:** Palette swaps interpolate along shortest OKLCH hue arcs over `350ms` and sync Windows 11 `DWMWA_BORDER_COLOR` automatically.
