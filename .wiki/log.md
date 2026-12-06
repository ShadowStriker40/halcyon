# Halcyon Cortex Log

> Append-only chronological ledger of architectural decisions, wave completions, and CI milestones.
> Format: `## [YYYY-MM-DD] action | subject`

## [2026-12-03] create | Halcyon Cortex & Wave 1 initialized
- Project renamed from Vespera to **Halcyon** (`ShadowStriker40/halcyon`, `GPL-3.0-or-later`).
- Added 6-mode Adaptive Multi-GPU & Power Governor (`halcyon-gpu`) covering `AutoHybrid`, `DedicatedGpu`, `IntegratedGpu`, `SplitHybrid`, `LowEndFeatherweight`, `GamingMode`, and `DcBatterySaver`.
- Established 4-tier compaction-immune memory architecture: `AGENTS.md`, `.agents/skills/halcyon-cortex/SKILL.md`, `scripts/sync-cortex.mjs`, and `.wiki/`.

## [2026-12-03] complete | Wave 1 bedrock, 10-crate Rust workspace, DESIGN.md & CI/CD
- `DESIGN.md` passed `@google/design.md` lint (0 errors, 0 warnings) and exported `assets/themes/tokens.dtcg.json`.
- Staged 179 open-source assets (fonts, 4 animation JSONs, 74 WAVs, 69 sprites, 30 scheme files) with `LICENSE` and `CREDITS.md`.
- Implemented all 10 workspace crates and generated all 10 Cortex API cards (`scripts/sync-cortex.mjs --check` passing).
- Configured `.github/workflows/build-and-release.yml`, `installer/halcyon.nsi`, and `installer/package-portable.ps1`.

## [2026-12-03] verify | Wave 1 100% GREEN on GitHub Actions Windows 11 Cloud CI
- Resolved all Clippy `-D warnings` lints across `halcyon-gpu`, `halcyon-win11`, `halcyon-shell`, and `halcyon-studio`, enabled `tokio` `signal` feature, and installed NSIS (`choco install nsis`) + Cargo `cache-on-failure: true` in `.github/workflows/build-and-release.yml`.
- **Green CI Run:** `47092162548` (commit `caf023d46123db3bc769af8db0facd6c438b98f6`, duration `7m53s` on `windows-latest`).
- **Verified Gates:** `designmd lint` (0 errors/0 warnings), `sync-cortex.mjs --check` (10 crates, 37 files, 6386 LOC), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets`, `cargo build --workspace --release` (LTO).
- **Uploaded Artifact:** `Halcyon-Windows11-x64` (Artifact ID `15711182363`, `33,007,657` bytes / ~31.48 MB, containing `Halcyon-Setup-x64.exe` and `Halcyon-Portable-x64.zip`).

## [2026-12-03] verify | Wave 2 100% GREEN on GitHub Actions Windows 11 Cloud CI (Pre-`/compact` Checkpoint)
- Bundled official SIL OFL `JetBrainsMono-Medium.ttf` (`assets/fonts/`) and added `ab_glyph = "0.2"` + Win32 telemetry features (`Win32_Storage_FileSystem`, `Win32_System_SystemInformation`).
- Upgraded `halcyon-gpu` (`create_compositor_instance` using `Dx12SwapchainKind::DxgiFromVisual` + `resolve_wgpu_adapter`).
- Extended `halcyon-win11` (all `unsafe` strictly isolated here): `overlay_window.rs` (`WS_EX_NOREDIRECTIONBITMAP` transparent overlay, `WM_NCHITTEST` SDF passthrough, `HasWindowHandle`/`HasDisplayHandle`), `keepawake.rs` (`SetThreadExecutionState` + timed expiry), and `live_desktop.rs` (running window enumerator, activation/minimize-all, keyboard layout/lock query, CPU/RAM/Disk telemetry).
- Built full Wave 2 `halcyon-ui` (`#![deny(unsafe_code)]`): `compositor.rs` (multi-pass DX12 `ShellCompositor` + Dual-Kawase `0..=3` passes + `build_shell_frame`), `primitives.rs` + `ui_primitives.wgsl` (instanced SDF rects, progress rings, premultiplied `R8Unorm` atlas quads), `glyph_atlas.rs` (`Google Sans Flex` + tabular `JetBrains Mono` + 32 uniform-stroke SDF vector icons), `bar.rs` (4-Edge Bar, all 30 built-in widgets, 12 individually draggable `statusIcon:*` items, hover/click popouts, live Drag-and-Drop placement engine), and `dock.rs` (Magnifying/Island/Intellihide Dock with exact raised-cosine magnification & window dodging).
- Wired live event-driven `FramePacer` 0-FPS idle loop into `halcyon-shell` and added `bar-widgets`, `move-widget`, `set-bar-edge`, and `configure-dock` subcommands to `halcyon-studio`.
- **Green CI Run:** `47135301001` (commit `36ea8479d974acf67b0f0bc4c8fab92cd2338a1b`, duration `4m36s` on `windows-latest`).
- **Verified Gates:** `designmd lint` (0 errors/0 warnings), `sync-cortex.mjs --check` (`10 crates, 46 files, 11,975 LOC`), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets`, `cargo build --workspace --release` (LTO).
- **Uploaded Artifact:** `Halcyon-Windows11-x64` (Artifact ID `15739244358`, `34,791,446` bytes / ~33.18 MB, containing `Halcyon-Setup-x64.exe` and `Halcyon-Portable-x64.zip`).
- **Next After `/compact`:** Orient via `halcyon/.wiki/STATE.md`, `halcyon/.wiki/index.md`, `halcyon/.wiki/specs/07-drawers-launcher-ai-utilities.md`, and `halcyon/.wiki/crates/*.md`, then architect and execute **Wave 3**.

## [2026-12-06] verify | Wave 3 100% GREEN on GitHub Actions Windows 11 Cloud CI
- Added verified `windows = "0.58"` (COM CoreAudio/WASAPI + WinRT GSMTC), expanded `windows-sys = "0.59"` (`Win32_System_Console`, `Win32_System_Pipes`, `Win32_System_IO`, `Win32_UI_Input`, `Win32_System_DataExchange`, `Win32_NetworkManagement_IpHelper`, `Win32_Devices_Display`), and Windows SChannel-backed `reqwest = "0.12"`.
- Extended `halcyon-audio` (`#![deny(unsafe_code)]`) with `SpectrumAnalyzer::decay_step` (0-FPS idle settling), `AudioSystemSnapshot`, and pure-Rust RIFF WAV `UiSoundBank` (`sfx.rs`).
- Extended `halcyon-services` (`#![deny(unsafe_code)]`) with recursive-descent math & unit conversion engine (`calculator.rs`), `fzf`-style fuzzy scorer (`fuzzy.rs`), live Open-Meteo `WeatherClient` (`weather.rs`), `WallhavenClient` (`wallhaven.rs`), atomic Markdown `NotesStore` (`notes.rs`), and searchable Unicode symbol catalog (`emoji_catalog.rs`).
- Built complete Wave 3 `halcyon-win11` OS bridges (all `unsafe` strictly isolated here with `// SAFETY:` comments): `input_hooks.rs` (`WH_KEYBOARD_LL` with solo `Win` masking + `Ctrl+Shift+Alt+R` protection), `touchpad.rs` (Precision Touchpad `WM_INPUT` 3/4-finger gesture recognizer), `osd_suppress.rs` (reversible compact native OSD cloaking + `Dxva2` brightness), `audio_bridge.rs` (`IAudioEndpointVolume` + lazy `AUDCLNT_STREAMFLAGS_LOOPBACK` FFT + `PlaySoundW`), `media_gsmtc.rs` (WinRT GSMTC metadata & transport), `clipboard.rs` (`CF_UNICODETEXT` ring buffer), `app_indexer.rs` (Start Menu apps + local wallpapers + `SPI_SETDESKWALLPAPER`), `conpty.rs` (`CreatePseudoConsole` + 16-color VT/ANSI parser), `live_desktop.rs` (`GetIfTable2` network throughput), and `overlay_window.rs` (`set_keyboard_interactive` + `FocusReturn`).
- Built Wave 3 `halcyon-ui` surfaces (`#![deny(unsafe_code)]`): 2048px `GlyphAtlas` + 50 geometric vector icons, `push_sparkline` / `push_progress_bar`, `osd.rs` (all 6 `OsdStyle` variants), `launcher.rs` (Command Launcher + all 3 `WallpaperSwitcherLayout` modes), `dashboard.rs` (7-Tab Top Dashboard + `TelemetryHistory`), and `build_shell_frame_with_drawers` in `compositor.rs`.
- Wired live into `halcyon-shell` (with dynamic OKLCH wallpaper re-extraction, `180ms` 3-finger tap/`Win+S` deduplication, lazy ConPTY spawn, and 0-FPS idle WASAPI gating) and added Wave 3 CLI controls (`set-osd-style`, `set-wallpaper-layout`, `eval-math`, `list-apps`) to `halcyon-studio`.
- **Green CI Run:** `47645120335` (commit `114bcb2`, duration `8m32s` on `windows-latest`).
- **Verified Gates:** `designmd lint` (0 errors/0 warnings), `sync-cortex.mjs --check` (`10 crates, 65 files, 21,992 LOC`), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets`, `cargo build --workspace --release` (LTO).
- **Uploaded Artifact:** `Halcyon-Windows11-x64` (Artifact ID `15985348731`, `37,560,301` bytes / ~35.82 MB, containing `Halcyon-Setup-x64.exe` and `Halcyon-Portable-x64.zip`).
