---
title: "Halcyon Live Project State"
created: 2026-12-03
updated: 2026-12-03
type: summary
tags: [cortex, architecture, rust]
---

# Halcyon Live Project State

- **Project:** Halcyon (`github.com/ShadowStriker40/halcyon`, `GPL-3.0-or-later`, Author: **ShadowStriker40**)
- **Active Wave:** **Wave 2 Verified Green on CI** (Run [`47135301001`](https://github.com/ShadowStriker40/halcyon/actions/runs/47135301001), artifact `Halcyon-Windows11-x64` — 33.18 MB) -> **Next: Wave 3**
- **Build Target:** Windows 11 x86_64 via GitHub Actions Cloud CI (`windows-latest` -> `Halcyon-Setup-x64.exe` + `Halcyon-Portable-x64.zip`)
- **Latest Verified CI:** `PASS` — Commit `36ea847` / Run `47135301001` / Artifact ID `15739244358` (`Halcyon-Windows11-x64`, 34,791,446 bytes, `10 crates, 46 files, 11,975 LOC`)
- **Related:** [[index]], [[CODE_GRAPH]], [[01-liquid-frame-and-shaders]], [[03-adaptive-gpu-and-power-governor]], [[04-win11-deep-integration]], [[06-bar-dock-and-widgets]], [[07-drawers-launcher-ai-utilities]]

## Wave Progress Ledger
- [x] Reference teardown of `caelestia-dots`, `caelestia-kde` (v2.7.6 + `port/Rust-v2`), `midnight-shell`, and `quickshell`
- [x] Architectural alignment (`/grill-me` 6 decisions locked)
- [x] **Wave 1 (Verified Green on CI — Run `47092162548`):** Cortex Memory System (`AGENTS.md`, `.wiki/`, `sync-cortex.mjs`), WCAG-linted `DESIGN.md` (0 errors, 0 warnings), curated assets, complete `halcyon-config`, `halcyon-theme`, `halcyon-gpu`, `halcyon-win11` core + Panic Restore, `halcyon-wm`, `halcyon-audio`, `halcyon-services`, `halcyon-ui` WGSL shaders & SDF hit-test, `halcyon-shell` + `halcyon-studio` binaries, NSIS `Halcyon-Setup-x64.exe` + `Halcyon-Portable-x64.zip` on `windows-latest`.
- [x] **Wave 2 (Verified Green on CI — Run `47135301001`, Commit `36ea847`):** Bundled OFL `JetBrainsMono-Medium.ttf` + `ab_glyph` shelf `GlyphAtlas` (tabular digits + 32 uniform-stroke SDF geometric vector icons), `halcyon-gpu` DX12 DirectComposition visual instance (`DxgiFromVisual`) + adapter resolver, `halcyon-win11` borderless `OverlayWindow` (`WS_EX_NOREDIRECTIONBITMAP`, `WM_NCHITTEST` SDF passthrough, `HasWindowHandle`/`HasDisplayHandle`), `KeepAwakeController`, live Windows 11 window enumerator & CPU/RAM/Disk telemetry poller, `halcyon-ui` multi-pass DX12 `ShellCompositor` (Dual-Kawase `0..=3` passes + `liquid_frame.wgsl` backdrop blend + instanced `ui_primitives.wgsl`), 4-Edge Bar (all 30 built-in widgets, 12 individually draggable `statusIcon:*` items, hover/click popouts, live Drag-and-Drop placement engine), Magnifying / Island / Intellihide macOS Dock (exact raised-cosine magnification + window dodging), wired live into `halcyon-shell` (`FramePacer` 0-FPS idle loop) and `halcyon-studio` CLI.
- [ ] **Wave 3 (Next):** Morphing Drawers, Command Launcher (`Win`, `Win+S`, and 3-Finger Precision Touchpad Tap — Apps, Fuzzy Search, Math, Clipboard, Emoji, 3-Layout Wallpaper Switcher), native Windows OSD suppression + all 6 Volume/Brightness OSD styles, and Top Dashboard (GSMTC Media, live WASAPI `rustfft` Visualizer, Performance Sparklines, Weather, Notes, Wallhaven, ConPTY Terminal).
- [ ] **Wave 4:** Hybrid Window Manager (`Ctrl+Drag` Tear-Off Float, 9 Workspaces, 3/4-Finger Swipe), `Win+Tab` Live Thumbnail Overview, AI/Notification Sidebar, Utilities & Nearby Quick Share
- [ ] **Wave 5:** Video/GIF/Depth Wallpapers, Floating Lyrics, M3 Shapes, Shimeji Cat, Bad Apple Shader, Region OCR/Lens/Color Picker, 3-Column Windows Hello Lock Screen
- [ ] **Wave 6:** Full Halcyon Studio 9-Category GUI (`halcyon.exe`), Slop-Diagnostic 0/10 Audit, GitHub Auto-Updater & Public v1.0 Release

## Hard Architectural Invariants
1. **Always-On Safety:** Every Windows UI mutation (`Shell_TrayWnd`, `SHAppBarMessage`, `Winlogon\Shell`) journals original state to `restore-journal.json` first; `Ctrl+Shift+Alt+R` restores stock Windows 11 in < 200ms from an isolated watchdog thread.
2. **Zero CPU Fallback Lag:** All rendering runs on DirectX 12 (`wgpu` + DirectComposition) governed by `halcyon-gpu`'s 6 modes + dirty-rect **0-FPS idle pacing**.
3. **Zero AI Slop:** Strictly bound to `DESIGN.md` (`Liquid Quartz & Adaptive Chroma`, `Google Sans Flex` + `JetBrains Mono` tabular numerals, zero emoji icons, >= 4.5:1 WCAG AA contrast).
