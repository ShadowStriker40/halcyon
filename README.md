# Halcyon

**A pure-Rust, DX12 GPU-accelerated desktop environment and deep shell replacement for Windows 11.**

> Authored by **ShadowStriker40** | Licensed under **GPL-3.0-or-later** | Visual System: **Liquid Quartz & Adaptive Chroma** ([DESIGN.md](./DESIGN.md))

---

## What Is Halcyon?

Like installing a flagship custom launcher on Android—except engineered natively into the Windows 11 compositor, window manager, input pipeline, audio loopback, notification bus, and lock screen—**Halcyon** replaces Windows 11's Taskbar, Start Menu, Search, Action Center, Volume/Brightness OSDs, `Win+Tab` Overview, and Lock Screen with a cohesive **120/240Hz DirectX 12 (`wgpu` + DirectComposition)** shell powered by true circular-arc liquid border fillets (`smin`) and real-time OKLCH wallpaper color adaptation.

### Core Highlights
- **100% Pure Rust (Zero Electron / Zero WebView2 RAM Bloat):** Multi-crate architecture compiled with LTO for sub-second startup and minimal memory footprint.
- **Dual-Engine Windows Takeover + Instant Panic Restore:**
  - **Deep Cloak Mode *(Default)*:** Launches at `HIGH_PRIORITY_CLASS` on boot, hides 100% of stock Windows 11 chrome while keeping invisible Explorer COM/File-Dialog plumbing alive so zero games or apps glitch.
  - **Pure Shell Mode *(Optional)*:** Directly replaces `Winlogon\Shell` with strict executable verification.
  - **Hardwired `Ctrl + Shift + Alt + R` Panic Watchdog:** Runs on an isolated Win32 message thread backed by transactional `restore-journal.json`—restores stock Windows 11 in under 200ms even if the GPU UI freezes.
- **6-Mode Adaptive Multi-GPU & Power Governor (`halcyon-gpu`):**
  - `AutoHybrid` (120Hz iGPU chrome keeping laptop dGPU in 0W sleep)
  - `DedicatedGpu` (Discrete NVIDIA/AMD max-shader mode)
  - `IntegratedGpu` (Strict iGPU pin for quiet laptops & CUDA/AI VRAM preservation)
  - `SplitHybrid` (iGPU DirectComposition present + dGPU offscreen compute)
  - `LowEndFeatherweight` (0 blur passes, `< 35 MB` RAM for older hardware/VMs)
  - Automatic **`GamingMode`** (0.0% background GPU + DND hold on fullscreen games) & **`DcBatterySaver`** + **0-FPS Idle Pacing**.
- **Hybrid Window Manager (`halcyon-wm`):** 1-click toggle between Classic Floating, Dwindle Auto-Tiling, Master-Stack, and Monocle—featuring **`Ctrl + Drag` Persistent Tear-Off Floating** (detached windows stay where you drop them instead of snapping back).
- **Liquid Quartz & Adaptive Chroma (`halcyon-theme` + `halcyon-ui`):** Pure-Rust OKLCH wallpaper extractor with automatic WCAG AA contrast enforcement, 14 curated studio color schemes, 4 expressive 6-point motion profiles, Dual-Kawase smoked-quartz glass, and `Google Sans Flex` + `JetBrains Mono` tabular typography.

---

## Workspace Architecture (10 Crates)

| Crate | Purpose |
| --- | --- |
| `halcyon-config` | 24-domain typed `config.toml`, 4 expressive motion curves, quarantine recovery, portable mode, live file watcher |
| `halcyon-theme` | Pure-Rust OKLCH/OKLab color math, `< 15ms` wallpaper chroma extraction, WCAG AA solver, 14 curated presets |
| `halcyon-gpu` | 6-mode DX12/DXGI adapter selector, AC/DC/Gaming `PowerGovernor`, and 0-FPS idle `FramePacer` |
| `halcyon-win11` | Isolated safe Win32/WinRT FFI: Deep Cloak, Pure Shell, `SHAppBarMessage`, `HIGH_PRIORITY_CLASS`, `RestoreJournal`, `Ctrl+Shift+Alt+R` Panic Watchdog |
| `halcyon-wm` | 9 virtual workspaces, Dwindle/Master-Stack tiling, persistent `Ctrl+Drag` Tear-Off Floating |
| `halcyon-audio` | Pure-Rust logarithmic `rustfft` Cava spectrum analyzer & BeatTracker |
| `halcyon-services` | Synced LRC lyrics parser, named DND hold registry, notification/media/AI/telemetry contracts |
| `halcyon-ui` | WGSL Liquid Quartz shaders (`liquid_frame.wgsl`, `kawase_blur.wgsl`, `badapple_mask.wgsl`), interruptible `Spring1D` physics, exact SDF `WM_NCHITTEST` mirror |
| `halcyon-shell` | High-priority Windows 11 desktop shell daemon (`halcyon-shell.exe`) |
| `halcyon-studio` | Halcyon Studio control center & 1-Tap Master Switch (`halcyon.exe`) |

---

## Cloud Builds & Downloads

Every commit pushed to `main` builds automatically on GitHub Actions (`windows-latest`) and publishes:
- **`Halcyon-Setup-x64.exe`** — One-click modern Windows 11 installer with clean automatic Windows-restore uninstaller.
- **`Halcyon-Portable-x64.zip`** — Zero-install portable package (includes `portable.flag` and `EMERGENCY-RESTORE-WINDOWS.bat`).

## Roadmap
- [x] **Wave 1:** Halcyon Cortex memory architecture, WCAG-linted `DESIGN.md`, curated assets, complete `halcyon-config`, `halcyon-theme`, `halcyon-gpu`, `halcyon-win11` core + Panic Restore, foundational crates, and automated `.exe`/`.zip` Cloud CI/CD.
- [ ] **Wave 2:** DirectComposition DX12 Liquid Quartz Frame, Dual-Kawase Blur, 4-Edge Bar (26+ Widgets & DnD Editor), Magnifying Dock.
- [ ] **Wave 3:** Morphing Drawers, Command Launcher (`Win` + 3-Finger Touchpad Tap), 6 OSD Styles, Top Dashboard + ConPTY Terminal.
- [ ] **Wave 4:** Live Win32 Hybrid Window Manager hooks, `Win+Tab` `DwmRegisterThumbnail` Overview, WinRT Notifications + Ollama/Cloud AI Sidebar, Utilities & Nearby Quick Share.
- [ ] **Wave 5:** Video/GIF/Depth Wallpapers, Floating Lyrics, M3 Shapes, Shimeji Cat, Bad Apple Shader, Region OCR/Lens Suite & 3-Column Windows Hello Lock Screen.
- [ ] **Wave 6:** Full 9-Category Halcyon Studio GUI, 0/10 Anti-Slop Audit, Auto-Updater & v1.0 Public Release.

See [CREDITS.md](./CREDITS.md) for open-source inspirations and bundled asset attributions.
