---
title: "07 — Morphing Drawers, Command Launcher, AI Sidebar, Utilities & 6 OSDs"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [drawers, launcher, dashboard, sidebar, osd]
---

# 07 — Morphing Drawers, Command Launcher, AI Sidebar, Utilities & 6 OSDs

Related: [[01-liquid-frame-and-shaders]], [[04-win11-deep-integration]], [[halcyon-audio]], [[halcyon-services]]

## 1. Command Launcher (`Win`, `Win+S`, and 3-Finger Touchpad Tap)
- **Command / Inspect Surface** — opens in `< 12ms` with instant fuzzy matching (`nucleo` / `fzf`-style scoring).
- **Modes:** App Grid/List/Compact, File & Command Runner (`>` prefix), Instant Math Calculator (`=` prefix), Clipboard History (`Win+V`), Emoji & Symbol Picker (`Win+Shift+V`), Keybind Cheatsheet (`Win+/`), Animation & Scheme Switcher, Window Switcher (`Alt+Tab` List & Grid with live thumbnails), and **3-Layout Wallpaper Switcher** (Bottom Strip with Images/Animated/Videos filters, Slanted 3D Perspective Carousel, and Hexagonal Honeycomb Grid).

## 2. Top Dashboard Drawer (`Win+D` / Top Edge / 4-Finger Swipe Down)
- **Monitor Surface** with 7 tabbed panels:
  1. `Dash` (Calendar, Weather summary, Quick Media, User profile)
  2. `Media` (Album art, GSMTC transport controls, live WASAPI `rustfft` Cava audio visualizer)
  3. `Performance` (Tabular CPU/temp thermal bar, GPU/VRAM, Storage bars, live Network upload/download sparkline, Memory gauge)
  4. `Weather` (Hourly & 7-day Open-Meteo forecast)
  5. `Notes` (Markdown scratchpad auto-saved locally)
  6. `Wallhaven` (Direct browse/search/1-click download & OKLCH recolor)
  7. `Terminal` (Embedded Windows ConPTY developer console with history & autocomplete)

## 3. Right Notification & AI Sidebar (`Win+N` / `Win+B`)
- **Notifications Tab:** Live WinRT `UserNotificationListener` grouped by app, interactive reply/dismiss actions, named DND holds (`user`, `focus`, `gaming`, `lockGame`).
- **AI Assistant Tab:** Native streaming client for local **Ollama**, **OpenAI-compatible**, and **Claude** APIs with consent-gated Halcyon shell tool calls (change theme, toggle GPU mode, adjust settings).
- **News Tab** + **Playable Dino / Kurukuru Mini-Game**.

## 4. Utilities Drawer (`Win+A`) & 6 Volume/Brightness OSD Styles
- **Utilities:** 2×6 Quick Toggles grid (Wi-Fi, Bluetooth, Mic, GPU/Gaming Mode, Night Light, Keep Awake, Hotspot, Focus/DND, Tiling Mode), Countdown Timers, Screen Recorder controls, and LAN **Nearby Quick Share** (`prost` + `p256`/`aes-gcm`).
- **6 Selectable OSD Styles** (suppressing Windows' native OSD): `Edge` (default liquid extrusion), `Pill`, `Compact`, `Radial`, `FloatingCard`, and `MinimalBar`.
