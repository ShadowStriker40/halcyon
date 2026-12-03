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
