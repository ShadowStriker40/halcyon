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
