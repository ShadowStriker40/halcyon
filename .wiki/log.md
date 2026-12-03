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
