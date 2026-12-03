---
title: "05 — Hybrid Window Manager & Tear-Off Persistent Floating"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [window-manager, win11, overview, rust]
---

# 05 — Hybrid Window Manager & Tear-Off Persistent Floating

Related: [[04-win11-deep-integration]], [[06-bar-dock-and-widgets]], [[halcyon-wm]]

## 1. Switchable Per-Workspace Layout Engine (`halcyon-wm`)
Users toggle freely between **Classic Floating**, **Dwindle Auto-Tiling**, **Master-Stack Auto-Tiling**, and **Monocle Focus** globally or per workspace (`1..=9`) with a 1-click Bar / Quick-Toggle pill.

## 2. "Tear-Off" Persistent Floating (Solving Hyprland's Snap-Back Annoyance)
In Hyprland, dragging a tiled window with a modifier snaps back into the tiling tree upon release unless explicitly toggled first. Halcyon upgrades this behavior:
- **Normal `Ctrl + Drag` (configurable modifier):** Tears the window cleanly out of the binary split tree, promotes it to `WindowPlacement::Floating { rect, pinned_by_tear_off: true }`, reflows remaining tiles smoothly, and **keeps the dragged window permanently floating** at the exact drop coordinates.
- **Re-Tiling:** Dragging the floating window into a glowing edge/slot drop zone (or pressing `Win + V`) smoothly re-inserts it back into the tile tree.

## 3. Automatic Exclusions & Windows 11 Polish
- Automatically floats transient dialogs (`WS_EX_DLGMODALFRAME`, `WS_POPUP` owned windows), UAC/installer wizards, Picture-in-Picture windows, and fullscreen games.
- Respects `SHAppBarMessage` workarea insets + configurable inner/outer gaps (`8px` default).
- Syncs focused window border color via `DwmSetWindowAttribute(DWMWA_BORDER_COLOR)` and rounded corners via `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND`.

## 4. `Win+Tab` Workspace Overview & Live Window Inspector
- Zooms out workspaces `1..=9` using zero-copy `DwmRegisterThumbnail` live window streams.
- Hovering/clicking any window thumbnail opens the **Window Inspector Card**: live geometry (`x, y, w × h`), process name, workspace pills (`1–9`), Floating/Pinned state toggle, Minimize, Maximize, and Kill controls.
