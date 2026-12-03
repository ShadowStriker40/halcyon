# Halcyon Cortex Wiki Schema

## Domain
Engineering specifications, Windows 11 systems architecture, WGSL shader mathematics, motion physics, design tokens, and auto-generated Rust/WGSL API cards for **Halcyon** (`github.com/ShadowStriker40/halcyon`, `GPL-3.0-or-later`, authored by **ShadowStriker40**).

## Conventions
- File names: lowercase, hyphens, no spaces (`01-liquid-frame-and-shaders.md`).
- Every wiki page starts with YAML frontmatter (`title`, `created`, `updated`, `type`, `tags`).
- Cross-reference related pages using `[[wikilinks]]` (minimum 2 outbound links per page).
- `crates/*.md` and `CODE_GRAPH.md` are **auto-generated** by `node scripts/sync-cortex.mjs` — never edit them by hand.
- `STATE.md` holds live wave progress, latest commit/CI status, and active invariants; update at the end of every milestone.
- `log.md` is append-only chronological history (`## [YYYY-MM-DD] action | subject`).

## Tag Taxonomy
- Architecture: `architecture`, `shaders`, `motion`, `theming`, `gpu`, `power`, `win11`, `window-manager`
- Surfaces: `bar`, `dock`, `drawers`, `launcher`, `dashboard`, `sidebar`, `osd`, `overview`, `lockscreen`, `studio`
- Engineering: `rust`, `wgsl`, `ci-cd`, `packaging`, `safety`, `cortex`, `crate-api`
