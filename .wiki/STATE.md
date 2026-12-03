---
title: "Halcyon Live Project State"
created: 2026-12-03
updated: 2026-12-03
type: summary
tags: [cortex, architecture, rust]
---

# Halcyon Live Project State

- **Project:** Halcyon (`github.com/ShadowStriker40/halcyon`, `GPL-3.0-or-later`, Author: **ShadowStriker40**)
- **Active Wave:** **Wave 1 Verified Green on CI** (Run [`47092162548`](https://github.com/ShadowStriker40/halcyon/actions/runs/47092162548), artifact `Halcyon-Windows11-x64` — 31.48 MB) -> **Starting Wave 2**
- **Build Target:** Windows 11 x86_64 via GitHub Actions Cloud CI (`windows-latest` -> `Halcyon-Setup-x64.exe` + `Halcyon-Portable-x64.zip`)
- **Latest Verified CI:** `PASS` — Commit `caf023d` / Run `47092162548` / Artifact ID `15711182363` (`Halcyon-Windows11-x64`, 33,007,657 bytes)
- **Related:** [[index]], [[CODE_GRAPH]], [[03-adaptive-gpu-and-power-governor]], [[04-win11-deep-integration]]

## Wave Progress Ledger
- [x] Reference teardown of `caelestia-dots`, `caelestia-kde` (v2.7.6 + `port/Rust-v2`), `midnight-shell`, and `quickshell`
- [x] Architectural alignment (`/grill-me` 6 decisions locked)
- [x] **Wave 1 (Verified Green on CI):** Cortex Memory System (`AGENTS.md`, `.wiki/`, `sync-cortex.mjs`), WCAG-linted `DESIGN.md` (0 errors, 0 warnings), curated assets (179 files), complete `halcyon-config`, `halcyon-theme`, `halcyon-gpu`, `halcyon-win11` core + Panic Restore, `halcyon-wm`, `halcyon-audio`, `halcyon-services`, `halcyon-ui` WGSL shaders & SDF hit-test, `halcyon-shell` + `halcyon-studio` binaries, NSIS `Halcyon-Setup-x64.exe` + `Halcyon-Portable-x64.zip` verified on GitHub Actions `windows-latest` (Run `47092162548`).
- [ ] **Wave 2:** DirectComposition DX12 Liquid Quartz Frame, Dual-Kawase Blur, 4-Edge Bar (26+ Widgets & DnD), Magnifying Dock
- [ ] **Wave 3:** Morphing Drawers, Command Launcher (`Win` + 3-Finger Touchpad Tap), 6 OSD Styles, Top Dashboard (Media, WASAPI Visualizer, Sparklines, Weather, Notes, Wallhaven, ConPTY Terminal)
- [ ] **Wave 4:** Hybrid Window Manager (`Ctrl+Drag` Tear-Off Float, 9 Workspaces, 3/4-Finger Swipe), `Win+Tab` Live Thumbnail Overview, AI/Notification Sidebar, Utilities & Nearby Quick Share
- [ ] **Wave 5:** Video/GIF/Depth Wallpapers, Floating Lyrics, M3 Shapes, Shimeji Cat, Bad Apple Shader, Region OCR/Lens/Color Picker, 3-Column Windows Hello Lock Screen
- [ ] **Wave 6:** Full Halcyon Studio 9-Category GUI (`halcyon.exe`), Slop-Diagnostic 0/10 Audit, GitHub Auto-Updater & Public v1.0 Release

## Hard Architectural Invariants
1. **Always-On Safety:** Every Windows UI mutation (`Shell_TrayWnd`, `SHAppBarMessage`, `Winlogon\Shell`) journals original state to `restore-journal.json` first; `Ctrl+Shift+Alt+R` restores stock Windows 11 in < 200ms from an isolated watchdog thread.
2. **Zero CPU Fallback Lag:** All rendering runs on DirectX 12 (`wgpu` + DirectComposition) governed by `halcyon-gpu`'s 6 modes + dirty-rect **0-FPS idle pacing**.
3. **Zero AI Slop:** Strictly bound to `DESIGN.md` (`Liquid Quartz & Adaptive Chroma`, `Google Sans Flex` + `JetBrains Mono` tabular numerals, zero emoji icons, >= 4.5:1 WCAG AA contrast).
