---
title: "halcyon-wm API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-wm
files: 1
loc: 907
---

# `halcyon-wm` — Public API & Symbol Card

> Hybrid Window Manager: 9 virtual workspaces, Dwindle & Master-Stack tiling, and Ctrl+Drag persistent Tear-Off Floating
> **Internal Dependencies:** [[halcyon-config]], [[halcyon-win11]]
> **External Dependencies:** `serde`
> **Size:** 1 files, 907 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-wm/src/lib.rs` (907 LOC)
```rust
// L15
pub struct WindowId(pub usize);
// L19
pub enum WindowPlacement {
  Tiled,
  Floating { rect: PixelRect, torn_off: bool },
  Minimized,
}
// L30
pub enum FocusDirection {
  Left,
  Right,
  Up,
  Down,
}
// L39
pub enum DragResolution {
  TornOffToFloat,
  SnappedBackToTile,
  UpdatedFloatRect,
  SwappedOrReflowed,
  Untracked,
}
// L54
pub struct ManagedWindow {
  pub id: WindowId,
  pub title: String,
  pub process_name: String,
  pub class_name: String,
  pub pid: u32,
  pub workspace: u8,
  pub placement: WindowPlacement,
  pub is_pinned_all_workspaces: bool,
}
// L67
pub struct WindowGeometryUpdate {
  pub id: WindowId,
  pub rect: PixelRect,
}
// L74
pub struct WorkspaceState {
  pub index: u8,
  pub layout: WindowLayoutMode,
  pub master_ratio: f32,
  pub window_order: Vec<WindowId>,
  pub focused: Option<WindowId>,
}
// L84
pub struct WorkspaceManager {
  active_workspace: u8,
  workspace_count: u8,
  inner_gap: i32,
  outer_gap: i32,
  workspaces: BTreeMap<u8, WorkspaceState>,
  windows: BTreeMap<WindowId, ManagedWindow>,
}
// L96
pub fn new( workspace_count: u8, default_layout: WindowLayoutMode, inner_gap: i32, outer_gap: i32, ) -> Self
// L128
pub const fn active_workspace(&self) -> u8 {
  self.active_workspace
}
// L134
pub const fn workspace_count(&self) -> u8 {
  self.workspace_count
}
// L140
pub fn active_layout(&self) -> WindowLayoutMode
// L149
pub fn workspace_layout(&self, ws: u8) -> Option<WindowLayoutMode>
// L154
pub fn set_gaps(&mut self, inner_gap: i32, outer_gap: i32)
// L160
pub fn adjust_master_ratio(&mut self, delta: f32)
// L168
pub fn occupied_workspaces_mask(&self) -> u16
// L179
pub fn switch_workspace(&mut self, target: u8) -> bool
// L189
pub fn set_active_layout(&mut self, layout: WindowLayoutMode)
// L209
pub fn add_window( &mut self, id: WindowId, title: impl Into<String>, process_name: impl Into<String>, initial_rect: PixelRect, force_float: bool, )
// L223
pub fn add_window_detailed( &mut self, id: WindowId, title: impl Into<String>, process_name: impl Into<String>, class_name: impl Into<String>, pid: u32, initial_rect: PixelRect,
// L289
pub fn remove_window(&mut self, id: WindowId)
// L302
pub fn window(&self, id: WindowId) -> Option<&ManagedWindow>
// L308
pub fn all_windows(&self) -> Vec<&ManagedWindow>
// L322
pub fn windows_on_workspace(&self, ws_idx: u8) -> Vec<&ManagedWindow>
// L341
pub fn focused_window(&self) -> Option<WindowId>
// L348
pub fn set_focused(&mut self, id: WindowId)
// L358
pub fn set_minimized(&mut self, id: WindowId, minimized: bool, fallback_rect: PixelRect)
// L377
pub fn update_title(&mut self, id: WindowId, title: String)
// L385
pub fn tear_off_to_float(&mut self, id: WindowId, drop_rect: PixelRect) -> bool
// L398
pub fn retile_window(&mut self, id: WindowId) -> bool
// L408
pub fn toggle_float( &mut self, id: WindowId, fallback_rect: PixelRect, ) -> Option<WindowPlacement>
// L425
pub fn toggle_pin_all_workspaces(&mut self, id: WindowId) -> Option<bool>
// L432
pub fn move_window_to_workspace(&mut self, id: WindowId, target_ws: u8) -> bool
// L464
pub fn handle_move_size_end( &mut self, id: WindowId, final_rect: PixelRect, workarea: PixelRect, ctrl_held: bool, ctrl_tear_off_enabled: bool, snap_to_edge_enabled: bool,
// L542
pub fn focus_direction( &mut self, dir: FocusDirection, workarea: PixelRect, ) -> Option<WindowId>
// L596
pub fn workspace_visibility_partition(&self) -> (Vec<WindowId>, Vec<WindowId>)
// L611
pub fn compute_active_layout(&self, workarea: PixelRect) -> Vec<WindowGeometryUpdate>
// L683
pub fn should_auto_float( class_name: &str, process_name: &str, is_dialog_or_popup: bool, is_resizable: bool, explicit_rules: &[String], ) -> bool
```
