---
title: "06 — 4-Edge Bar, 26+ Widgets & Magnifying macOS Dock"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [bar, dock, architecture, rust]
---

# 06 — 4-Edge Bar, 26+ Widgets & Magnifying macOS Dock

Related: [[01-liquid-frame-and-shaders]], [[05-hybrid-window-manager]], [[07-drawers-launcher-ai-utilities]]

## 1. Configurable 4-Edge Bar (Left, Right, Top, Bottom)
- Supports **Continuous Liquid Frame** (extruding seamlessly from the screen border via `smin`) OR **Floating Island Mode** (detached smoked-quartz pill with 4 rounded corners).
- **Live Drag-and-Drop Editor:** Users enter Edit Mode directly on the desktop to drag widgets between Left/Center/Right zones, reorder tray items, or add plugin widgets without editing config files.

## 2. Complete 26+ Built-In Widget Catalog
- **Navigation & Identity:** `logo` (Halcyon / OS mark), `workspaces` (1–9 pills with elongated active indicator + live swipe scrub), `appmenu` (active app title/icon + quick workspace move popout), `layoutToggle` (1-click Floating / Dwindle / Master-Stack switch), `greeter` (optional time-based greeting + optional character card).
- **Center / Dock Zone:** `dock` (integrated bar mode OR decoupled independent floating pill dock).
- **System & Telemetry:** `tray` (Win32 notification icon host with overflow), `updateIndicator`, `github` (contribution/notification tracker), `media` (GSMTC track ticker + play/pause), `clock` (`JetBrains Mono` tabular clock), `statusIcons` (Wi-Fi/Ethernet, Audio, Bluetooth, Battery), `kbLayout`, `notificationsIndicator` (unread badge + DND state), `perfCpu`, `perfMemory`, `perfGpu`, `perfStorage`, `perfNetwork`, `perfBattery`, `peripheralBattery` (ring/fill glyph for Xbox/DualSense controllers, mice, headsets — hides when none connected), `gpuModePill` (live `iGPU`/`dGPU`/`Gaming`/`DC` badge), `weather`, `notes`, `shortcuts`, `screencapture`, `keepawake`, `power`.

## 3. Independent Magnifying Dock
- Configurable dock placement (Bottom/Left/Right), fixed or content-fitted length, parabolic icon magnification on hover, Intellihide (auto-hides when maximized window touches dock), Island Mode, active/minimized app indicator pips, and regex pin matching.
