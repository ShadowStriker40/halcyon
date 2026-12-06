# Halcyon — Repository Rules (Cortex Bootloader)

You are inside the **Halcyon** repository (`github.com/ShadowStriker40/halcyon`, `GPL-3.0-or-later`, authored by **ShadowStriker40**).

## Mandatory Cortex Orientation Protocol
Before editing any crate or after any context compaction:
1. Read `.wiki/STATE.md` and `.wiki/index.md`.
2. Read `.wiki/crates/<crate-name>.md` for exact public Rust/WGSL signatures instead of grepping raw implementation files.
3. Read the relevant `.wiki/specs/*.md` and `DESIGN.md` for behavioral, mathematical, and visual requirements.
4. After any `.rs` or `.wgsl` edit, run `node scripts/sync-cortex.mjs` to regenerate `.wiki/CODE_GRAPH.md` and `.wiki/crates/*.md`, then update `.wiki/STATE.md` and `.wiki/log.md`.

## Hard Quality Gates
- Zero `todo!()`, `unimplemented!()`, or production `unwrap()` / `expect()`.
- `#![deny(unsafe_code)]` on every crate except `halcyon-win11` (where every `unsafe` FFI block must have a `// SAFETY:` invariant).
- Always journal OS mutations via `RestoreJournal` before modifying Windows taskbar, workarea, or `Winlogon\Shell`, and never break `Ctrl + Shift + Alt + R` Panic Restore.
- Always honor `halcyon-gpu`'s 6 rendering/power modes and 0-FPS idle frame pacing.
- Validate `DESIGN.md` via `npx -y -p @google/design.md designmd lint DESIGN.md` whenever tokens change.
- **Mandatory Local Pre-Push Verification (`x86_64-pc-windows-gnu`):** Never push until `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings`, `cargo test --workspace --target x86_64-pc-windows-gnu`, `node scripts/sync-cortex.mjs --check`, `node scripts/precheck-rust.mjs`, and `designmd lint DESIGN.md` all pass locally with 0 errors and 0 warnings.
- Cloud CI (`windows-latest`) compiles LTO MSVC binaries for all 10 crates and builds `Halcyon-Setup-x64.exe` and `Halcyon-Portable-x64.zip` in a single green push.
