---
title: "08 — Desktop Layers, 3-Column Lock Screen, Halcyon Studio & Packaging"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [lockscreen, studio, packaging, ci-cd]
---

# 08 — Desktop Layers, 3-Column Lock Screen, Halcyon Studio & Packaging

Related: [[01-liquid-frame-and-shaders]], [[03-adaptive-gpu-and-power-governor]], [[04-win11-deep-integration]]

## 1. Desktop Immersion Layers (`halcyon-shell`)
- **Wallpapers:** Static images, hardware-decoded MP4/GIF video wallpapers (automatically paused in Gaming Mode / DC Battery / maximized window), and optional foreground depth-layer masking (`WallpaperDepth`) so the Desktop Clock sits behind foreground hills/subjects.
- **Desktop Widgets:** `DesktopClock` (`Google Sans Flex` + tabular `JetBrains Mono`), `FloatingLyrics` (LRCLIB synced + romanized), `EdgeAudioVisualizer` (symmetric bottom-edge WASAPI Cava bars), and 1-click optional playful extras (`DesktopShapes` M3 blobs, `ShimejiCat` physics pet, `BadApple` UI material shader mask).
- **Region Tools:** `Win+Shift+S` Screenshot, `Win+Shift+D` Native Windows Media OCR (`Windows.Media.Ocr`), `Win+Shift+A` Visual Search / Google Lens, `Win+Shift+C` Loupe Color Picker (HEX/OKLCH/RGB), `Win+Ctrl+S` MP4 Screen Recorder.

## 2. Native 3-Column Frosted Lock Screen (`Win+L` & Instant-Boot-Lock)
- Runs on a dedicated topmost DirectComposition surface blocking shell/desktop hotkeys until authenticated via Microsoft's official **Windows Hello API (`UserConsentVerifier` — PIN, Fingerprint, Face)**.
- **Frost-Thaw Frame-Synchronized Reveal:** Renders blurred wallpaper (`radius 64`) on first frame, then thaws smoothly on `frame_swapped >= 2` while content settles from `0.98 -> 1.00`.
- **3-Column Landscape Layout (collapses to 1 column in portrait):**
  - *Left:* `WeatherCard`, `HalcyonfetchCard` (Windows 11 / GPU / CPU + 6 palette dots), `MediaCard`.
  - *Center:* Stacked `ClockWidget`, pentagon-clipped `ProfileAvatar`, `GreetingPill`, morphing M3 `Password/Hello Pill`, Session controls.
  - *Right:* `ResourcesCard` (CPU/Temp/RAM/Disk rings) + live `NotifDock` flipping into the playable **Dino Game** (holding named `lockGame` DND).

## 3. Halcyon Studio App (`halcyon.exe`) & Packaging
- **Configure Surface:** 3-pane layout (Category Rail -> Searchable Controls -> **Live Interactive Mini-Viewport Preview**) across **9 Categories** (*Appearance, GPU & Power, Desktop & Tiling, Bar & Dock, Drawers & OSD, Network & Audio, AI & Utilities, Shortcuts & Touchpad, System & Updates*), anchored by the prominent **1-Tap Enable / Disable Halcyon Master Switch** and Panic Restore status banner.
- **Packaging (`windows-latest` CI/CD):**
  - `Halcyon-Setup-x64.exe` (NSIS LZMA modern installer with optional `LogonTrigger` boot task + complete clean Uninstaller).
  - `Halcyon-Portable-x64.zip` (zero-install portable folder containing `portable.flag` keeping all config/state local).
