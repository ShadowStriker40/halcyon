//! `halcyon-wm` — Hybrid Window Manager with Dwindle/Master-Stack auto-tiling and
//! persistent `Ctrl + Drag` Tear-Off Floating.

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
    Floating {
        rect: PixelRect,
        torn_off: bool,
    },
    /// Temporarily minimized.
    Minimized,
}

/// Tracked window metadata inside a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedWindow {
    pub id: WindowId,
    pub title: String,
    pub process_name: String,
    pub workspace: u8,
    pub placement: WindowPlacement,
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
    }

    /// Inserts a newly opened window into the active workspace.
    pub fn add_window(
        &mut self,
        id: WindowId,
        title: impl Into<String>,
        process_name: impl Into<String>,
        initial_rect: PixelRect,
        force_float: bool,
    ) {
        let ws_idx = self.active_workspace;
        let layout = self
            .workspaces
            .get(&ws_idx)
            .map(|w| w.layout)
            .unwrap_or(WindowLayoutMode::Floating);

        let placement = if force_float || layout == WindowLayoutMode::Floating {
            WindowPlacement::Floating {
                rect: initial_rect,
                torn_off: false,
            }
        } else {
            WindowPlacement::Tiled
        };

        self.windows.insert(
            id,
            ManagedWindow {
                id,
                title: title.into(),
                process_name: process_name.into(),
                workspace: ws_idx,
                placement,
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

    /// Moves a window cleanly to another workspace (`1..=9`), e.g. from the Overview Window Inspector.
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
        }
        if let Some(next) = self.workspaces.get_mut(&target_ws) {
            next.window_order.push(id);
            next.focused = Some(id);
        }
        true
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
        // Window 1 gets left half (~945px wide).
        let w1 = initial.iter().find(|u| u.id == WindowId(1)).unwrap().rect;
        assert_eq!(w1.left, 10);
        assert!(w1.width() > 900 && w1.width() < 970);

        // Ctrl+Drag Tear-Off detaches Window 2 to a persistent floating rect; Window 1 & 3 reflow 50/50.
        let custom_drop = PixelRect::new(300, 200, 1100, 800);
        assert!(wm.tear_off_to_float(WindowId(2), custom_drop));

        let after_tear = wm.compute_active_layout(workarea);
        let w2 = after_tear.iter().find(|u| u.id == WindowId(2)).unwrap().rect;
        assert_eq!(w2, custom_drop, "torn-off window must stay where dropped");

        let w3 = after_tear.iter().find(|u| u.id == WindowId(3)).unwrap().rect;
        assert_eq!(w3.height(), 1060, "remaining tiled windows reflow cleanly");
    }
}
