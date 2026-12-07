# Halcyon `v1.0.0`

**A pure-Rust, DX12 GPU-accelerated desktop environment and deep shell replacement for Windows 11.**

> Authored by **ShadowStriker40** | Licensed under **GPL-3.0-or-later** | Visual System: **Liquid Quartz & Adaptive Chroma** ([DESIGN.md](./DESIGN.md), `0/10` AI-Slop Verified, WCAG AA/AAA Enforced)

---

## What Is Halcyon?

Engineered natively into the Windows 11 compositor, window manager, input pipeline, WASAPI loopback audio engine, WinRT notification bus, and Windows Hello biometric API, **Halcyon** replaces Windows 11's Taskbar, Start Menu, Search, Action Center, Volume/Brightness OSDs, `Win+Tab` Overview, and Lock Screen with a cohesive **120/240Hz DirectX 12 (`wgpu` + DirectComposition)** desktop environment powered by true circular-arc liquid border fillets (`smin`) and real-time OKLCH wallpaper color adaptation.

### Quick Start (`v1.0.0`)
1. Download **`Halcyon-Setup-x64.exe`** (modern NSIS installer with clean uninstaller) or **`Halcyon-Portable-x64.zip`** (zero-install portable folder with `portable.flag`) from [GitHub Releases](https://github.com/ShadowStriker40/halcyon/releases/latest).
2. Double-click **`halcyon.exe`** (**Halcyon Studio**) to open the 3-Pane DX12 Control Center across all 9 categories with a live interactive desktop mini-viewport preview.
3. Click the Halcyon Gold **`Enable Halcyon (1-Tap)`** switch to transform Windows 11 live — every theme, GPU mode, layout, dock, OSD, or shortcut edit hot-reloads `halcyon-shell.exe` in real time.
4. **Always-On Escape Hatch:** Press **`Ctrl + Shift + Alt + R`** at any moment (or click **`Restore`** in Halcyon Studio, or run `EMERGENCY-RESTORE-WINDOWS.bat`) to restore stock Windows 11 Taskbar, Workareas, and uncloaked windows in `< 200ms`.

---

## Core Highlights
- **100% Pure Rust (`#![deny(unsafe_code)]` across 9/10 crates; all Win32/WinRT FFI isolated in `halcyon-win11`):** Zero Electron, zero WebView2 RAM bloat, compiled with thin LTO for instant boot.
- **Halcyon Studio (`halcyon.exe`):** 3-Pane `Configure` DX12 GUI (`9-Category Rail -> Fuzzy-Searchable Controls -> Live Interactive Mini-Viewport Preview`) with 14 visual studio theme swatches, live WCAG AA/AAA contrast audit, interactive shortcut keycap recorder, GitHub Releases auto-updater, and full headless CLI (`halcyon diagnostics`, `halcyon enable`, `halcyon disable`, `halcyon check-updates`, `halcyon panic-restore`).
- **Dual-Engine Windows Takeover + Instant Panic Restore:**
  - **Deep Cloak Mode *(Default)*:** Launches at `HIGH_PRIORITY_CLASS` on boot, cloaks stock Windows 11 chrome while keeping Explorer COM/File-Dialog plumbing alive so zero apps or games glitch.
  - **Pure Shell Mode *(Optional)*:** Directly replaces `Winlogon\Shell` with strict executable verification.
  - **Hardwired `Ctrl + Shift + Alt + R` Panic Watchdog:** Runs on an isolated Win32 message thread backed by transactional `restore-journal.json`.
- **6-Mode Adaptive Multi-GPU & Power Governor (`halcyon-gpu`):** `AutoHybrid`, `DedicatedGpu`, `IntegratedGpu`, `SplitHybrid`, `LowEndFeatherweight`, automatic **`GamingMode`** (0.0% background GPU + DND hold), **`DcBatterySaver`**, and dirty-rect **0-FPS Idle Pacing**.
- **Hybrid Window Manager (`halcyon-wm`):** 9 DWM-cloaked virtual workspaces (`Win+1..9`), 1-click toggle between Classic Floating, Dwindle Auto-Tiling, Master-Stack, and Monocle — featuring **`Ctrl + Drag` Persistent Tear-Off Floating** and live `Win+Tab` `DwmRegisterThumbnail` Overview + Window Inspector.
- **Desktop Immersion & Productivity Suite:** 4-Edge 30-Widget Bar with live Drag-and-Drop editing, Magnifying/Island/Intellihide macOS Dock, Command Launcher (`Win` + 3-Finger Touchpad Tap — Apps, `>` Commands, `=` Math/Units, `cb:` Clipboard, `:` Symbols, `win:` Windows, 3 Wallpaper Switcher layouts), 7-Tab Top Dashboard (Media + WASAPI FFT, Performance sparklines, Open-Meteo Weather, Markdown Notes, Wallhaven, interactive ConPTY Terminal), 6 OSD Styles, Right Sidebar (WinRT Alerts, Ollama/OpenAI/Claude AI with consent-gated tool cards, Hacker News, Dino/Kurukuru game), Utilities Drawer (Timers, MP4 Screen Recorder, LAN Nearby Quick Share), GIF/Depth Wallpapers, LRCLIB Floating Synced Lyrics, Shimeji Cat pet, Region Screenshot / native WinRT OCR / Visual Lens / 120fps Color Picker Loupe, and 3-Column Frosted **Windows Hello** Lock Screen.

---

## Essential Shortcuts & Touchpad Gestures

| Input | Action |
| --- | --- |
| **`Ctrl + Shift + Alt + R`** | **Emergency Panic Restore** (instant stock Windows 11 rollback) |
| **`Win`** / **3-Finger Tap** | Command Launcher (`=` Math, `>` Commands, `cb:` Clipboard, `:` Symbols) |
| **`Win + Tab`** / **3-Finger Swipe Up** | Live `DwmRegisterThumbnail` Workspace Overview & Window Inspector |
| **`Win + D`** / **`Win + N`** / **`Win + A`** | Top 7-Tab Dashboard / Right AI & Alerts Sidebar / Utilities & Quick Share |
| **`Win + 1..9`** / **3-Finger Swipe L/R** | Switch Virtual Workspaces 1–9 (`Win+Shift+1..9` moves focused window) |
| **`Ctrl + Drag`** / **`Win + F`** | Persistent Tear-Off Floating (stays floating where dropped) |
| **`Win + Shift + S / D / A / C`** | Region Screenshot / Native Windows OCR / Visual Lens / Color Picker Loupe |
| **`Win + L`** | 3-Column Frosted Windows Hello Lock Screen (with Dino flip dock) |

---

## Workspace Architecture (10 Crates)

| Crate | Purpose |
| --- | --- |
| `halcyon-config` | 24-domain typed `config.toml`, 4 expressive motion curves, quarantine recovery, portable mode, live file watcher |
| `halcyon-theme` | Pure-Rust OKLCH/OKLab color math, `< 15ms` wallpaper chroma extraction, WCAG AA/AAA solver, 14 curated presets |
| `halcyon-gpu` | 6-mode DX12/DXGI adapter selector (`DxgiFromVisual` + `DxgiFromHwnd`), AC/DC/Gaming `PowerGovernor`, 0-FPS `FramePacer` |
| `halcyon-win11` | Isolated safe Win32/WinRT FFI: Deep Cloak, Pure Shell, AppBar, `OverlayWindow`, `StudioWindow`, WinRT OCR/Notifications/Hello, ConPTY, `RestoreJournal`, Panic Watchdog |
| `halcyon-wm` | 9 virtual workspaces, Dwindle/Master-Stack/Monocle tiling, persistent `Ctrl+Drag` Tear-Off Floating |
| `halcyon-audio` | Pure-Rust logarithmic `rustfft` Cava spectrum analyzer, BeatTracker & pure-Rust WAV tactile SFX bank |
| `halcyon-services` | Async Weather, LRCLIB Synced Lyrics, Ollama/OpenAI/Claude AI, Wallhaven, Hacker News, Notes, Timers, LAN Quick Share & GitHub Release Auto-Updater |
| `halcyon-ui` | WGSL Liquid Quartz shaders (`liquid_frame`, `kawase_blur`, `m3_shapes`, `badapple_mask`, `ui_primitives`), 70 SDF icons, 2048px RGBA `SpriteAtlas`, Bar, Dock, Drawers, Overview, Desktop Layer, Lock Screen & 3-Pane Studio UI |
| `halcyon-shell` | High-priority Windows 11 desktop shell daemon (`halcyon-shell.exe`) with live `config.toml` hot-reload |
| `halcyon-studio` | Halcyon Studio 3-Pane DX12 Control Center, 1-Tap Master Switch & CLI (`halcyon.exe`) |

---

## Roadmap (`v1.0.0` Complete)
- [x] **Wave 1:** Halcyon Cortex memory architecture, WCAG-linted `DESIGN.md`, curated assets, core `halcyon-config`, `halcyon-theme`, `halcyon-gpu`, `halcyon-win11` + Panic Restore, and automated `.exe`/`.zip` Cloud CI/CD.
- [x] **Wave 2:** DirectComposition DX12 Liquid Quartz Frame, Dual-Kawase Blur, 4-Edge Bar (30 Widgets & Live DnD Editor), Magnifying/Island/Intellihide macOS Dock.
- [x] **Wave 3:** Morphing Drawers, Command Launcher (`Win` + 3-Finger Tap), 6 OSD Styles, 7-Tab Top Dashboard + ConPTY Terminal + WASAPI FFT Visualizer.
- [x] **Wave 4:** Live Win32 Hybrid Window Manager hooks (`Ctrl+Drag` Tear-Off Float), `Win+Tab` `DwmRegisterThumbnail` Overview, WinRT Notifications + Ollama/Cloud AI Sidebar, Utilities & LAN Nearby Quick Share.
- [x] **Wave 5:** Local GNU+LLVM-MinGW 6-gate preflight, GIF/Depth Wallpapers, LRCLIB Floating Lyrics, M3 Morphing Shapes, Shimeji Cat, Bad Apple Shader, Region Screenshot/OCR/Lens/Color Picker Loupe & 3-Column Windows Hello Lock Screen.
- [x] **Wave 6 (`v1.0.0`):** Full 3-Pane 9-Category **Halcyon Studio** DX12 GUI (`halcyon.exe`), real-time `config.toml` hot-reload, GitHub Releases Auto-Updater, 10-Point `0/10` Anti-Slop Audit & Official `v1.0.0` Public Release.

See [CREDITS.md](./CREDITS.md) for open-source inspirations and bundled asset attributions.
