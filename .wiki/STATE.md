---
title: "Halcyon Live Project State"
created: 2026-12-03
updated: 2026-12-06
type: summary
tags: [cortex, architecture, rust]
---

# Halcyon Live Project State

- **Project:** Halcyon (`github.com/ShadowStriker40/halcyon`, `GPL-3.0-or-later`, Author: **ShadowStriker40**)
- **Active Wave:** **Wave 3 Verified Green on CI** (Run [`47645120335`](https://github.com/ShadowStriker40/halcyon/actions/runs/47645120335), artifact `Halcyon-Windows11-x64` — 35.82 MB) -> **Next: Wave 4**
- **Build Target:** Windows 11 x86_64 via GitHub Actions Cloud CI (`windows-latest` -> `Halcyon-Setup-x64.exe` + `Halcyon-Portable-x64.zip`)
- **Latest Verified CI:** `PASS` — Commit `114bcb2` / Run `47645120335` / Artifact ID `15985348731` (`Halcyon-Windows11-x64`, 37,560,301 bytes, `10 crates, 65 files, 21,992 LOC`)
- **Related:** [[index]], [[CODE_GRAPH]], [[01-liquid-frame-and-shaders]], [[03-adaptive-gpu-and-power-governor]], [[04-win11-deep-integration]], [[06-bar-dock-and-widgets]], [[07-drawers-launcher-ai-utilities]]

## Wave Progress Ledger
- [x] Reference teardown of `caelestia-dots`, `caelestia-kde` (v2.7.6 + `port/Rust-v2`), `midnight-shell`, and `quickshell`
- [x] Architectural alignment (`/grill-me` 6 decisions locked)
- [x] **Wave 1 (Verified Green on CI — Run `47092162548`):** Cortex Memory System (`AGENTS.md`, `.wiki/`, `sync-cortex.mjs`), WCAG-linted `DESIGN.md` (0 errors, 0 warnings), curated assets, complete `halcyon-config`, `halcyon-theme`, `halcyon-gpu`, `halcyon-win11` core + Panic Restore, `halcyon-wm`, `halcyon-audio`, `halcyon-services`, `halcyon-ui` WGSL shaders & SDF hit-test, `halcyon-shell` + `halcyon-studio` binaries, NSIS `Halcyon-Setup-x64.exe` + `Halcyon-Portable-x64.zip` on `windows-latest`.
- [x] **Wave 2 (Verified Green on CI — Run `47135301001`, Commit `36ea847`):** Bundled OFL `JetBrainsMono-Medium.ttf` + `ab_glyph` shelf `GlyphAtlas` (tabular digits + 32 uniform-stroke SDF geometric vector icons), `halcyon-gpu` DX12 DirectComposition visual instance (`DxgiFromVisual`) + adapter resolver, `halcyon-win11` borderless `OverlayWindow` (`WS_EX_NOREDIRECTIONBITMAP`, `WM_NCHITTEST` SDF passthrough, `HasWindowHandle`/`HasDisplayHandle`), `KeepAwakeController`, live Windows 11 window enumerator & CPU/RAM/Disk telemetry poller, `halcyon-ui` multi-pass DX12 `ShellCompositor` (Dual-Kawase `0..=3` passes + `liquid_frame.wgsl` backdrop blend + instanced `ui_primitives.wgsl`), 4-Edge Bar (all 30 built-in widgets, 12 individually draggable `statusIcon:*` items, hover/click popouts, live Drag-and-Drop placement engine), Magnifying / Island / Intellihide macOS Dock (exact raised-cosine magnification + window dodging), wired live into `halcyon-shell` (`FramePacer` 0-FPS idle loop) and `halcyon-studio` CLI.
- [x] **Wave 3 (Verified Green on CI — Run `47645120335`, Commit `114bcb2`):** `halcyon-audio` `SpectrumAnalyzer::decay_step` + pure-Rust RIFF WAV `UiSoundBank`; `halcyon-services` recursive-descent math/unit calculator, `fzf`-style fuzzy scorer, live Open-Meteo Weather client, Wallhaven API v1 browser/downloader, atomic Markdown `NotesStore`, and Unicode symbol catalog; `halcyon-win11` `WH_KEYBOARD_LL` global hotkey hook (solo `Win` mask + `Ctrl+Shift+Alt+R` invariant), Precision Touchpad `WM_INPUT` 3/4-finger recognizer (`180ms` dedup), reversible native Windows 11 OSD suppression + `Dxva2` brightness, `WasapiAudioBridge` (render/mic `IAudioEndpointVolume` + lazy `AUDCLNT_STREAMFLAGS_LOOPBACK` FFT + async WAV playback), WinRT `GsmtcMediaBridge`, `CF_UNICODETEXT` `ClipboardHistoryManager`, Start Menu app & wallpaper indexer (`SPI_SETDESKWALLPAPER`), `GetIfTable2` live network throughput, `OverlayWindow::set_keyboard_interactive` + `FocusReturn`, and Windows `ConPtyTerminalSession` (16-color VT/ANSI parser); `halcyon-ui` 2048px `GlyphAtlas` + 50 geometric vector icons, sparkline primitives, **all 6 OSD styles** (`EdgeLiquid`, `Pill`, `Compact`, `Radial`, `FloatingCard`, `MinimalBar`), **Command Launcher** (Apps, `>` Commands, `=` Math, `cb:` Clipboard, `:` Symbols, `win:` Windows, and **all 3 Wallpaper Switcher layouts**: `BottomStrip`, `SlantedCarousel3d`, `HexagonalHoneycomb`), and **7-Tab Top Dashboard** (`Dash`, `Media` + WASAPI visualizer, `Performance` sparklines, `Weather`, `Notes`, `Wallhaven`, `Terminal`), wired live into `halcyon-shell` & `halcyon-studio`.
- [ ] **Wave 4 (Next):** Hybrid Window Manager (`SetWinEventHook`, `Ctrl+Drag` Tear-Off Float, 9 Workspaces, 3/4-Finger Swipe, `DWMWA_BORDER_COLOR`), `Win+Tab` Live `DwmRegisterThumbnail` Overview + Window Inspector, Right Sidebar (WinRT `UserNotificationListener`, Ollama/OpenAI/Claude AI Assistant, News, Dino Game), and Utilities Drawer (Quick Toggles, Timers, Screen Recorder, LAN Nearby Quick Share)
- [ ] **Wave 5:** Video/GIF/Depth Wallpapers, Floating Lyrics, M3 Shapes, Shimeji Cat, Bad Apple Shader, Region OCR/Lens/Color Picker, 3-Column Windows Hello Lock Screen
- [ ] **Wave 6:** Full Halcyon Studio 9-Category GUI (`halcyon.exe`), Slop-Diagnostic 0/10 Audit, GitHub Auto-Updater & Public v1.0 Release

## Hard Architectural Invariants
1. **Always-On Safety:** Every Windows UI mutation (`Shell_TrayWnd`, `SHAppBarMessage`, `Winlogon\Shell`) journals original state to `restore-journal.json` first; `Ctrl+Shift+Alt+R` restores stock Windows 11 in < 200ms from an isolated watchdog thread.
2. **Zero CPU Fallback Lag:** All rendering runs on DirectX 12 (`wgpu` + DirectComposition) governed by `halcyon-gpu`'s 6 modes + dirty-rect **0-FPS idle pacing**.
3. **Zero AI Slop:** Strictly bound to `DESIGN.md` (`Liquid Quartz & Adaptive Chroma`, `Google Sans Flex` + `JetBrains Mono` tabular numerals, zero emoji icons, >= 4.5:1 WCAG AA contrast).
