---
title: "halcyon-wm API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-wm
files: 1
loc: 392
---

# `halcyon-wm` — Public API & Symbol Card

> Hybrid Window Manager: 9 virtual workspaces, Dwindle & Master-Stack tiling, and Ctrl+Drag persistent Tear-Off Floating
> **Internal Dependencies:** [[halcyon-config]], [[halcyon-win11]]
> **External Dependencies:** `serde`
> **Size:** 1 files, 392 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-wm/src/lib.rs` (392 LOC)
```rust
// L15
pub struct WindowId(pub usize);
// L19
pub enum WindowPlacement {
  Tiled,
  Floating {
  rect: PixelRect,
  torn_off: bool,
  },
  Minimized,
}
// L33
pub struct ManagedWindow {
  pub id: WindowId,
  pub title: String,
  pub process_name: String,
  pub workspace: u8,
  pub placement: WindowPlacement,
}
// L43
pub struct WindowGeometryUpdate {
  pub id: WindowId,
  pub rect: PixelRect,
}
// L50
pub struct WorkspaceState {
  pub index: u8,
  pub layout: WindowLayoutMode,
  pub master_ratio: f32,
  pub window_order: Vec<WindowId>,
  pub focused: Option<WindowId>,
}
// L60
pub struct WorkspaceManager {
  active_workspace: u8,
  inner_gap: i32,
  outer_gap: i32,
  workspaces: BTreeMap<u8, WorkspaceState>,
  windows: BTreeMap<WindowId, ManagedWindow>,
}
// L71
pub fn new( workspace_count: u8, default_layout: WindowLayoutMode, inner_gap: i32, outer_gap: i32, ) -> Self
// L102
pub const fn active_workspace(&self) -> u8 {
  self.active_workspace
}
// L107
pub fn switch_workspace(&mut self, target: u8) -> bool
// L117
pub fn set_active_layout(&mut self, layout: WindowLayoutMode)
// L124
pub fn add_window( &mut self, id: WindowId, title: impl Into<String>, process_name: impl Into<String>, initial_rect: PixelRect, force_float: bool, )
// L167
pub fn remove_window(&mut self, id: WindowId)
// L180
pub fn tear_off_to_float(&mut self, id: WindowId, drop_rect: PixelRect) -> bool
// L193
pub fn retile_window(&mut self, id: WindowId) -> bool
// L203
pub fn move_window_to_workspace(&mut self, id: WindowId, target_ws: u8) -> bool
// L228
pub fn compute_active_layout(&self, workarea: PixelRect) -> Vec<WindowGeometryUpdate>
```
