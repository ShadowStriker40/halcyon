//! `halcyon-wm` — Hybrid Window Manager with 9 virtual workspaces, Dwindle/Master-Stack/Monocle
//! auto-tiling, persistent `Ctrl + Drag` Tear-Off Floating, directional focus, and auto-float rules.

#![deny(unsafe_code)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use halcyon_config::WindowLayoutMode;
use halcyon_win11::PixelRect;

/// Opaque cross-platform window handle identifier (wraps Win32 `HWND as usize`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WindowId(pub usize);

/// Placement state of a tracked window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowPlacement {
    /// Managed by the workspace's active tiling layout.
    Tiled,
    /// Detached and floating persistently (including via `Ctrl+Drag` Tear-Off).
    Floating { rect: PixelRect, torn_off: bool },
    /// Temporarily minimized.
    Minimized,
}

/// Cardinal focus navigation direction across active workspace windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FocusDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Outcome returned when a user finishes moving or resizing a tracked window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragResolution {
    /// Tiled window detached via `Ctrl+Drag` and locked into persistent floating at drop rect.
    TornOffToFloat,
    /// Torn-off floating window dropped along a workarea edge and re-inserted into the tile tree.
    SnappedBackToTile,
    /// Existing floating window updated to its new resting geometry.
    UpdatedFloatRect,
    /// Tiled window swapped with a sibling tile or reflowed cleanly into its slot.
    SwappedOrReflowed,
    /// Window handle was not tracked by the workspace manager.
    Untracked,
}

/// Tracked window metadata inside a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Computed layout target emitted for each tiled or floating window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometryUpdate {
    pub id: WindowId,
    pub rect: PixelRect,
}

/// Per-workspace container tracking layout mode, window order, and focus.
#[derive(Debug, Clone)]
pub struct WorkspaceState {
    pub index: u8,
    pub layout: WindowLayoutMode,
    pub master_ratio: f32,
    pub window_order: Vec<WindowId>,
    pub focused: Option<WindowId>,
}

/// Multi-workspace Hybrid Window Manager engine.
#[derive(Debug, Clone)]
pub struct WorkspaceManager {
    active_workspace: u8,
    workspace_count: u8,
    inner_gap: i32,
    outer_gap: i32,
    workspaces: BTreeMap<u8, WorkspaceState>,
    windows: BTreeMap<WindowId, ManagedWindow>,
}

impl WorkspaceManager {
    /// Initializes `1..=workspace_count` workspaces (clamped to `1..=9`).
    #[must_use]
    pub fn new(
        workspace_count: u8,
        default_layout: WindowLayoutMode,
        inner_gap: i32,
        outer_gap: i32,
    ) -> Self {
        let count = workspace_count.clamp(1, 9);
        let mut workspaces = BTreeMap::new();
        for idx in 1..=count {
            workspaces.insert(
                idx,
                WorkspaceState {
                    index: idx,
                    layout: default_layout,
                    master_ratio: 0.55,
                    window_order: Vec::new(),
                    focused: None,
                },
            );
        }
        Self {
            active_workspace: 1,
            workspace_count: count,
            inner_gap: inner_gap.max(0),
            outer_gap: outer_gap.max(0),
            workspaces,
            windows: BTreeMap::new(),
        }
    }

    /// Returns the currently active workspace index (`1..=9`).
    #[must_use]
    pub const fn active_workspace(&self) -> u8 {
        self.active_workspace
    }

    /// Returns configured total virtual workspace count (`1..=9`).
    #[must_use]
    pub const fn workspace_count(&self) -> u8 {
        self.workspace_count
    }

    /// Returns active workspace layout mode.
    #[must_use]
    pub fn active_layout(&self) -> WindowLayoutMode {
        self.workspaces
            .get(&self.active_workspace)
            .map(|w| w.layout)
            .unwrap_or(WindowLayoutMode::Floating)
    }

    /// Returns layout mode of workspace `ws`.
    #[must_use]
    pub fn workspace_layout(&self, ws: u8) -> Option<WindowLayoutMode> {
        self.workspaces.get(&ws).map(|w| w.layout)
    }

    /// Updates inner/outer gaps dynamically after config reload.
    pub fn set_gaps(&mut self, inner_gap: i32, outer_gap: i32) {
        self.inner_gap = inner_gap.max(0);
        self.outer_gap = outer_gap.max(0);
    }

    /// Adjusts Master-Stack primary pane ratio on the active workspace (`0.25..=0.80`).
    pub fn adjust_master_ratio(&mut self, delta: f32) {
        if let Some(ws) = self.workspaces.get_mut(&self.active_workspace) {
            ws.master_ratio = (ws.master_ratio + delta).clamp(0.25, 0.80);
        }
    }

    /// Returns a bitmask (`1 << (ws - 1)`) indicating which workspaces currently contain windows.
    #[must_use]
    pub fn occupied_workspaces_mask(&self) -> u16 {
        let mut mask = 0u16;
        for (&idx, ws) in &self.workspaces {
            if !ws.window_order.is_empty() && (1..=9).contains(&idx) {
                mask |= 1u16 << (idx - 1);
            }
        }
        mask
    }

    /// Switches active workspace if `target` exists.
    pub fn switch_workspace(&mut self, target: u8) -> bool {
        if self.workspaces.contains_key(&target) {
            self.active_workspace = target;
            true
        } else {
            false
        }
    }

    /// Toggles layout mode on the active workspace (e.g., Floating <-> Dwindle <-> MasterStack).
    pub fn set_active_layout(&mut self, layout: WindowLayoutMode) {
        if let Some(ws) = self.workspaces.get_mut(&self.active_workspace) {
            ws.layout = layout;
        }
        if layout != WindowLayoutMode::Floating {
            let ws_idx = self.active_workspace;
            for win in self.windows.values_mut() {
                if win.workspace == ws_idx {
                    if let WindowPlacement::Floating {
                        torn_off: false, ..
                    } = win.placement
                    {
                        win.placement = WindowPlacement::Tiled;
                    }
                }
            }
        }
    }

    /// Inserts a newly opened window into the active workspace (compact API).
    pub fn add_window(
        &mut self,
        id: WindowId,
        title: impl Into<String>,
        process_name: impl Into<String>,
        initial_rect: PixelRect,
        force_float: bool,
    ) {
        self.add_window_detailed(id, title, process_name, "", 0, initial_rect, force_float);
    }

    /// Inserts or refreshes a window with full Win32 metadata (class name & PID).
    /// Preserves existing workspace/placement if the window is already tracked.
    #[allow(clippy::too_many_arguments)]
    pub fn add_window_detailed(
        &mut self,
        id: WindowId,
        title: impl Into<String>,
        process_name: impl Into<String>,
        class_name: impl Into<String>,
        pid: u32,
        initial_rect: PixelRect,
        force_float: bool,
    ) {
        let title_str = title.into();
        let proc_str = process_name.into();
        let cls_str = class_name.into();

        if let Some(existing) = self.windows.get_mut(&id) {
            existing.title = title_str;
            if !proc_str.is_empty() {
                existing.process_name = proc_str;
            }
            if !cls_str.is_empty() {
                existing.class_name = cls_str;
            }
            if pid != 0 {
                existing.pid = pid;
            }
            return;
        }

        let ws_idx = self.active_workspace;
        let layout = self
            .workspaces
            .get(&ws_idx)
            .map(|w| w.layout)
            .unwrap_or(WindowLayoutMode::Floating);

        let placement = if force_float || layout == WindowLayoutMode::Floating {
            WindowPlacement::Floating {
                rect: initial_rect,
                torn_off: force_float,
            }
        } else {
            WindowPlacement::Tiled
        };

        self.windows.insert(
            id,
            ManagedWindow {
                id,
                title: title_str,
                process_name: proc_str,
                class_name: cls_str,
                pid,
                workspace: ws_idx,
                placement,
                is_pinned_all_workspaces: false,
            },
        );
        if let Some(ws) = self.workspaces.get_mut(&ws_idx) {
            if !ws.window_order.contains(&id) {
                ws.window_order.push(id);
            }
            ws.focused = Some(id);
        }
    }

    /// Removes a closed window cleanly from tracking.
    pub fn remove_window(&mut self, id: WindowId) {
        if let Some(removed) = self.windows.remove(&id) {
            if let Some(ws) = self.workspaces.get_mut(&removed.workspace) {
                ws.window_order.retain(|&w| w != id);
                if ws.focused == Some(id) {
                    ws.focused = ws.window_order.last().copied();
                }
            }
        }
    }

    /// Looks up tracked metadata for `id`.
    #[must_use]
    pub fn window(&self, id: WindowId) -> Option<&ManagedWindow> {
        self.windows.get(&id)
    }

    /// Returns all tracked windows across all workspaces in deterministic workspace order.
    #[must_use]
    pub fn all_windows(&self) -> Vec<&ManagedWindow> {
        let mut out = Vec::with_capacity(self.windows.len());
        for ws in self.workspaces.values() {
            for &id in &ws.window_order {
                if let Some(win) = self.windows.get(&id) {
                    out.push(win);
                }
            }
        }
        out
    }

    /// Returns tracked windows residing on workspace `ws` (plus pinned sticky windows).
    #[must_use]
    pub fn windows_on_workspace(&self, ws_idx: u8) -> Vec<&ManagedWindow> {
        let mut out = Vec::new();
        if let Some(ws) = self.workspaces.get(&ws_idx) {
            for &id in &ws.window_order {
                if let Some(win) = self.windows.get(&id) {
                    out.push(win);
                }
            }
        }
        for win in self.windows.values() {
            if win.is_pinned_all_workspaces && win.workspace != ws_idx {
                out.push(win);
            }
        }
        out
    }

    /// Returns the currently focused tracked window on the active workspace.
    #[must_use]
    pub fn focused_window(&self) -> Option<WindowId> {
        self.workspaces
            .get(&self.active_workspace)
            .and_then(|w| w.focused)
    }

    /// Records OS focus transition for `id`.
    pub fn set_focused(&mut self, id: WindowId) {
        if let Some(win) = self.windows.get(&id) {
            let ws_idx = win.workspace;
            if let Some(ws) = self.workspaces.get_mut(&ws_idx) {
                ws.focused = Some(id);
            }
        }
    }

    /// Updates minimized state for `id`.
    pub fn set_minimized(&mut self, id: WindowId, minimized: bool, fallback_rect: PixelRect) {
        let active_layout = self.active_layout();
        if let Some(win) = self.windows.get_mut(&id) {
            if minimized {
                win.placement = WindowPlacement::Minimized;
            } else if matches!(win.placement, WindowPlacement::Minimized) {
                win.placement = if active_layout == WindowLayoutMode::Floating {
                    WindowPlacement::Floating {
                        rect: fallback_rect,
                        torn_off: false,
                    }
                } else {
                    WindowPlacement::Tiled
                };
            }
        }
    }

    /// Updates window title in-place if tracked.
    pub fn update_title(&mut self, id: WindowId, title: String) {
        if let Some(win) = self.windows.get_mut(&id) {
            win.title = title;
        }
    }

    /// Detaches a tiled window via `Ctrl + Drag` into a **persistent floating window**
    /// that remains at `drop_rect` instead of snapping back into the tiling tree.
    pub fn tear_off_to_float(&mut self, id: WindowId, drop_rect: PixelRect) -> bool {
        if let Some(win) = self.windows.get_mut(&id) {
            win.placement = WindowPlacement::Floating {
                rect: drop_rect,
                torn_off: true,
            };
            true
        } else {
            false
        }
    }

    /// Re-attaches a floating/torn-off window back into the workspace's tiling layout.
    pub fn retile_window(&mut self, id: WindowId) -> bool {
        if let Some(win) = self.windows.get_mut(&id) {
            win.placement = WindowPlacement::Tiled;
            true
        } else {
            false
        }
    }

    /// Toggles `id` between Tiled and persistent Floating placement (`Win+F` / Window Inspector).
    pub fn toggle_float(
        &mut self,
        id: WindowId,
        fallback_rect: PixelRect,
    ) -> Option<WindowPlacement> {
        let win = self.windows.get_mut(&id)?;
        win.placement = match win.placement {
            WindowPlacement::Tiled => WindowPlacement::Floating {
                rect: fallback_rect,
                torn_off: true,
            },
            WindowPlacement::Floating { .. } | WindowPlacement::Minimized => WindowPlacement::Tiled,
        };
        Some(win.placement)
    }

    /// Toggles whether `id` stays pinned/visible across all virtual workspaces.
    pub fn toggle_pin_all_workspaces(&mut self, id: WindowId) -> Option<bool> {
        let win = self.windows.get_mut(&id)?;
        win.is_pinned_all_workspaces = !win.is_pinned_all_workspaces;
        Some(win.is_pinned_all_workspaces)
    }

    /// Moves a window cleanly to another workspace (`1..=9`), e.g. via `Win+Shift+N` or Overview Inspector.
    pub fn move_window_to_workspace(&mut self, id: WindowId, target_ws: u8) -> bool {
        if !self.workspaces.contains_key(&target_ws) {
            return false;
        }
        let Some(win) = self.windows.get_mut(&id) else {
            return false;
        };
        let prev_ws = win.workspace;
        if prev_ws == target_ws {
            return true;
        }
        win.workspace = target_ws;

        if let Some(old) = self.workspaces.get_mut(&prev_ws) {
            old.window_order.retain(|&w| w != id);
            if old.focused == Some(id) {
                old.focused = old.window_order.last().copied();
            }
        }
        if let Some(next) = self.workspaces.get_mut(&target_ws) {
            if !next.window_order.contains(&id) {
                next.window_order.push(id);
            }
            next.focused = Some(id);
        }
        true
    }

    /// Resolves a completed Win32 move/resize drag (`EVENT_SYSTEM_MOVESIZEEND`):
    /// - `Ctrl + Drag` on a tiled window tears it off into persistent floating at `final_rect`.
    /// - Dragging a torn-off window into a screen edge (within 28px of `workarea`) optionally re-tiles it.
    /// - Dragging a tiled window without `Ctrl` swaps slots if dropped over another tiled window.
    pub fn handle_move_size_end(
        &mut self,
        id: WindowId,
        final_rect: PixelRect,
        workarea: PixelRect,
        ctrl_held: bool,
        ctrl_tear_off_enabled: bool,
        snap_to_edge_enabled: bool,
    ) -> DragResolution {
        let Some(current) = self.windows.get(&id).copied_placement_ws() else {
            return DragResolution::Untracked;
        };

        match current.0 {
            WindowPlacement::Tiled => {
                if ctrl_held && ctrl_tear_off_enabled {
                    let _ = self.tear_off_to_float(id, final_rect);
                    return DragResolution::TornOffToFloat;
                }
                // Check if dropped center lands inside another tiled sibling to swap order.
                let drop_cx = (final_rect.left + final_rect.right) / 2;
                let drop_cy = (final_rect.top + final_rect.bottom) / 2;
                let layout_now = self.compute_active_layout(workarea);
                let swap_target = layout_now.iter().find_map(|u| {
                    if u.id != id
                        && matches!(
                            self.windows.get(&u.id).map(|w| w.placement),
                            Some(WindowPlacement::Tiled)
                        )
                        && drop_cx >= u.rect.left
                        && drop_cx <= u.rect.right
                        && drop_cy >= u.rect.top
                        && drop_cy <= u.rect.bottom
                    {
                        Some(u.id)
                    } else {
                        None
                    }
                });
                if let (Some(other_id), Some(ws)) =
                    (swap_target, self.workspaces.get_mut(&current.1))
                {
                    let pos_a = ws.window_order.iter().position(|&w| w == id);
                    let pos_b = ws.window_order.iter().position(|&w| w == other_id);
                    if let (Some(a), Some(b)) = (pos_a, pos_b) {
                        ws.window_order.swap(a, b);
                    }
                }
                DragResolution::SwappedOrReflowed
            }
            WindowPlacement::Floating { torn_off, .. } => {
                let ws_layout = self
                    .workspace_layout(current.1)
                    .unwrap_or(WindowLayoutMode::Floating);
                let near_edge = (final_rect.left - workarea.left).abs() <= 28
                    || (workarea.right - final_rect.right).abs() <= 28
                    || (final_rect.top - workarea.top).abs() <= 28;
                if torn_off
                    && snap_to_edge_enabled
                    && ws_layout != WindowLayoutMode::Floating
                    && near_edge
                {
                    let _ = self.retile_window(id);
                    return DragResolution::SnappedBackToTile;
                }
                if let Some(win) = self.windows.get_mut(&id) {
                    win.placement = WindowPlacement::Floating {
                        rect: final_rect,
                        torn_off,
                    };
                }
                DragResolution::UpdatedFloatRect
            }
            WindowPlacement::Minimized => DragResolution::Untracked,
        }
    }

    /// Moves focus spatially (`Left`/`Right`/`Up`/`Down`) to the nearest window on the active workspace.
    pub fn focus_direction(
        &mut self,
        dir: FocusDirection,
        workarea: PixelRect,
    ) -> Option<WindowId> {
        let layout = self.compute_active_layout(workarea);
        if layout.len() <= 1 {
            return layout.first().map(|u| u.id);
        }
        let current_id = self
            .focused_window()
            .filter(|id| layout.iter().any(|u| u.id == *id))
            .unwrap_or(layout[0].id);

        let cur_rect = layout.iter().find(|u| u.id == current_id)?.rect;
        let cur_cx = (cur_rect.left + cur_rect.right) as f32 * 0.5;
        let cur_cy = (cur_rect.top + cur_rect.bottom) as f32 * 0.5;

        let mut best: Option<(WindowId, f32)> = None;
        for cand in &layout {
            if cand.id == current_id {
                continue;
            }
            let cx = (cand.rect.left + cand.rect.right) as f32 * 0.5;
            let cy = (cand.rect.top + cand.rect.bottom) as f32 * 0.5;
            let dx = cx - cur_cx;
            let dy = cy - cur_cy;

            let matches_dir = match dir {
                FocusDirection::Left => dx < -12.0,
                FocusDirection::Right => dx > 12.0,
                FocusDirection::Up => dy < -12.0,
                FocusDirection::Down => dy > 12.0,
            };
            if !matches_dir {
                continue;
            }
            let score = match dir {
                FocusDirection::Left | FocusDirection::Right => dx.abs() + dy.abs() * 2.2,
                FocusDirection::Up | FocusDirection::Down => dy.abs() + dx.abs() * 2.2,
            };
            if best.is_none_or(|(_, best_score)| score < best_score) {
                best = Some((cand.id, score));
            }
        }

        let target = best.map(|(id, _)| id)?;
        self.set_focused(target);
        Some(target)
    }

    /// Partitions all tracked windows into `(visible_on_active_ws, cloaked_on_inactive_ws)`.
    /// Windows with `is_pinned_all_workspaces == true` always remain visible.
    #[must_use]
    pub fn workspace_visibility_partition(&self) -> (Vec<WindowId>, Vec<WindowId>) {
        let mut visible = Vec::new();
        let mut cloaked = Vec::new();
        for win in self.windows.values() {
            if win.workspace == self.active_workspace || win.is_pinned_all_workspaces {
                visible.push(win.id);
            } else {
                cloaked.push(win.id);
            }
        }
        (visible, cloaked)
    }

    /// Computes exact target pixel rectangles for every window on the active workspace.
    #[must_use]
    pub fn compute_active_layout(&self, workarea: PixelRect) -> Vec<WindowGeometryUpdate> {
        let Some(ws) = self.workspaces.get(&self.active_workspace) else {
            return Vec::new();
        };

        let mut updates = Vec::new();
        let mut tiled_ids = Vec::new();

        for &id in &ws.window_order {
            if let Some(win) = self.windows.get(&id) {
                match win.placement {
                    WindowPlacement::Tiled => tiled_ids.push(id),
                    WindowPlacement::Floating { rect, .. } => {
                        updates.push(WindowGeometryUpdate { id, rect });
                    }
                    WindowPlacement::Minimized => {}
                }
            }
        }

        if tiled_ids.is_empty() {
            return updates;
        }

        let inner_area = workarea.inset(
            self.outer_gap,
            self.outer_gap,
            self.outer_gap,
            self.outer_gap,
        );

        match ws.layout {
            WindowLayoutMode::Floating => {}
            WindowLayoutMode::Monocle => {
                for id in tiled_ids {
                    updates.push(WindowGeometryUpdate {
                        id,
                        rect: inner_area,
                    });
                }
            }
            WindowLayoutMode::Dwindle => {
                solve_dwindle(&tiled_ids, inner_area, self.inner_gap, &mut updates);
            }
            WindowLayoutMode::MasterStack => {
                solve_master_stack(
                    &tiled_ids,
                    inner_area,
                    self.inner_gap,
                    ws.master_ratio,
                    &mut updates,
                );
            }
        }

        updates
    }
}

trait PlacementHelper {
    fn copied_placement_ws(&self) -> Option<(WindowPlacement, u8)>;
}

impl PlacementHelper for Option<&ManagedWindow> {
    fn copied_placement_ws(&self) -> Option<(WindowPlacement, u8)> {
        self.map(|w| (w.placement, w.workspace))
    }
}

/// Evaluates whether a newly discovered window should automatically float instead of tiling
/// (Win32 modal dialogs, copy progress windows, non-resizable utilities, PiP, and user rules).
#[must_use]
pub fn should_auto_float(
    class_name: &str,
    process_name: &str,
    is_dialog_or_popup: bool,
    is_resizable: bool,
    explicit_rules: &[String],
) -> bool {
    if is_dialog_or_popup || !is_resizable {
        return true;
    }
    let cls_lower = class_name.to_ascii_lowercase();
    if matches!(
        cls_lower.as_str(),
        "#32770"
            | "operationstatuswindow"
            | "credential dialog xaml host"
            | "taskmanagerwindow"
            | "msi_dialog"
    ) || cls_lower.contains("picture-in-picture")
        || cls_lower.contains("pip")
    {
        return true;
    }

    let proc_lower = process_name.to_ascii_lowercase();
    explicit_rules.iter().any(|rule| {
        let r = rule.trim().to_ascii_lowercase();
        !r.is_empty() && (proc_lower.contains(&r) || cls_lower.contains(&r))
    })
}

fn solve_dwindle(
    ids: &[WindowId],
    mut area: PixelRect,
    gap: i32,
    out: &mut Vec<WindowGeometryUpdate>,
) {
    let n = ids.len();
    for (idx, &id) in ids.iter().enumerate() {
        if idx + 1 == n {
            out.push(WindowGeometryUpdate { id, rect: area });
            break;
        }
        let split_horizontal = area.width() >= area.height();
        if split_horizontal {
            let half = (area.width() - gap) / 2;
            let left_rect = PixelRect::new(area.left, area.top, area.left + half, area.bottom);
            out.push(WindowGeometryUpdate {
                id,
                rect: left_rect,
            });
            area = PixelRect::new(area.left + half + gap, area.top, area.right, area.bottom);
        } else {
            let half = (area.height() - gap) / 2;
            let top_rect = PixelRect::new(area.left, area.top, area.right, area.top + half);
            out.push(WindowGeometryUpdate { id, rect: top_rect });
            area = PixelRect::new(area.left, area.top + half + gap, area.right, area.bottom);
        }
    }
}

fn solve_master_stack(
    ids: &[WindowId],
    area: PixelRect,
    gap: i32,
    master_ratio: f32,
    out: &mut Vec<WindowGeometryUpdate>,
) {
    if ids.len() == 1 {
        out.push(WindowGeometryUpdate {
            id: ids[0],
            rect: area,
        });
        return;
    }

    let ratio = master_ratio.clamp(0.25, 0.80);
    let master_w = ((area.width() - gap) as f32 * ratio).round() as i32;
    out.push(WindowGeometryUpdate {
        id: ids[0],
        rect: PixelRect::new(area.left, area.top, area.left + master_w, area.bottom),
    });

    let stack_left = area.left + master_w + gap;
    let stack = &ids[1..];
    let count = stack.len() as i32;
    let total_gaps = gap * (count - 1);
    let each_h = ((area.height() - total_gaps) / count).max(64);

    for (i, &id) in stack.iter().enumerate() {
        let y0 = area.top + (i as i32) * (each_h + gap);
        let y1 = if i + 1 == stack.len() {
            area.bottom
        } else {
            y0 + each_h
        };
        out.push(WindowGeometryUpdate {
            id,
            rect: PixelRect::new(stack_left, y0, area.right, y1),
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn dwindle_splits_three_windows_and_tear_off_persists_floating_rect() {
        let mut wm = WorkspaceManager::new(5, WindowLayoutMode::Dwindle, 10, 10);
        let workarea = PixelRect::new(0, 0, 1920, 1080);

        wm.add_window(WindowId(1), "Term", "wt.exe", workarea, false);
        wm.add_window(WindowId(2), "Code", "code.exe", workarea, false);
        wm.add_window(WindowId(3), "Browser", "firefox.exe", workarea, false);

        let initial = wm.compute_active_layout(workarea);
        assert_eq!(initial.len(), 3);
        let w1 = initial.iter().find(|u| u.id == WindowId(1)).unwrap().rect;
        assert_eq!(w1.left, 10);
        assert!(w1.width() > 900 && w1.width() < 970);

        // Ctrl+Drag Tear-Off detaches Window 2 to a persistent floating rect; Window 1 & 3 reflow 50/50.
        let custom_drop = PixelRect::new(300, 200, 1100, 800);
        assert_eq!(
            wm.handle_move_size_end(WindowId(2), custom_drop, workarea, true, true, true),
            DragResolution::TornOffToFloat
        );

        let after_tear = wm.compute_active_layout(workarea);
        let w2 = after_tear
            .iter()
            .find(|u| u.id == WindowId(2))
            .unwrap()
            .rect;
        assert_eq!(w2, custom_drop, "torn-off window must stay where dropped");

        let w3 = after_tear
            .iter()
            .find(|u| u.id == WindowId(3))
            .unwrap()
            .rect;
        assert_eq!(w3.height(), 1060, "remaining tiled windows reflow cleanly");

        // Edge-drop re-tiles torn-off window smoothly.
        let edge_drop = PixelRect::new(4, 40, 800, 700);
        assert_eq!(
            wm.handle_move_size_end(WindowId(2), edge_drop, workarea, false, true, true),
            DragResolution::SnappedBackToTile
        );
    }

    #[test]
    fn directional_focus_workspace_partition_and_auto_float_rules() {
        let mut wm = WorkspaceManager::new(9, WindowLayoutMode::MasterStack, 8, 8);
        let wa = PixelRect::new(0, 0, 1920, 1080);
        wm.add_window_detailed(
            WindowId(10),
            "Left",
            "code.exe",
            "Chrome_WidgetWin_1",
            100,
            wa,
            false,
        );
        wm.add_window_detailed(
            WindowId(20),
            "Right",
            "wt.exe",
            "CASCADIA_HOSTING_WINDOW_CLASS",
            101,
            wa,
            false,
        );
        wm.set_focused(WindowId(10));

        assert_eq!(
            wm.focus_direction(FocusDirection::Right, wa),
            Some(WindowId(20))
        );
        assert_eq!(
            wm.focus_direction(FocusDirection::Left, wa),
            Some(WindowId(10))
        );

        assert!(wm.move_window_to_workspace(WindowId(20), 2));
        assert_eq!(wm.occupied_workspaces_mask(), 0b11);
        let (vis, cloaked) = wm.workspace_visibility_partition();
        assert_eq!(vis, vec![WindowId(10)]);
        assert_eq!(cloaked, vec![WindowId(20)]);

        // Pinning keeps window visible across all workspaces.
        assert_eq!(wm.toggle_pin_all_workspaces(WindowId(20)), Some(true));
        let (vis2, cloaked2) = wm.workspace_visibility_partition();
        assert_eq!(vis2.len(), 2);
        assert!(cloaked2.is_empty());

        // Auto-float rules catch Win32 dialogs, non-resizable windows, and configured process rules.
        let rules = vec!["steam.exe".to_string(), "calculator".to_string()];
        assert!(should_auto_float(
            "#32770",
            "explorer.exe",
            false,
            true,
            &rules
        ));
        assert!(should_auto_float("App", "calc.exe", false, false, &rules));
        assert!(should_auto_float(
            "SDL_app",
            "steam.exe",
            false,
            true,
            &rules
        ));
        assert!(!should_auto_float(
            "Chrome_WidgetWin_1",
            "code.exe",
            false,
            true,
            &rules
        ));
    }
}
