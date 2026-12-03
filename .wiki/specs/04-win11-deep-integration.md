---
title: "04 — Windows 11 Deep Integration & Panic Restore Safety"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [win11, safety, architecture, rust]
---

# 04 — Windows 11 Deep Integration & Panic Restore Safety

Related: [[03-adaptive-gpu-and-power-governor]], [[05-hybrid-window-manager]], [[halcyon-win11]]

## 1. Dual-Engine Shell Takeover (`shell_cloak.rs`)
- **Deep Cloak Mode *(Default)*:**
  - Keeps `explorer.exe` invisible background COM/File-Dialog plumbing alive so zero games, installers, or legacy apps break.
  - Cloaks `Shell_TrayWnd` and all `Shell_SecondaryTrayWnd` handles via `ShowWindow(SW_HIDE)`.
  - Intercepts `VK_LWIN`, `VK_RWIN`, `Win+S`, `Win+A`, `Win+N`, `Win+Tab`, `Win+V`, `Win+L`, `Win+Shift+S`, and hardware Volume/Brightness keys via `WH_KEYBOARD_LL` -> routes directly to Halcyon's Launcher, Utilities, Sidebar, Overview, Clipboard, Lock Screen, Region Capture, and 6 OSDs.
  - Cloaks stock Windows 11 `XamlExplorerHostIslandWindow` volume/brightness OSD flyouts.
- **Pure Shell Mode *(Optional Advanced Toggle)*:**
  - Validates that `halcyon-shell.exe` exists and is readable on disk before writing `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell`.
  - Launches normal File Explorer windows on demand via `explorer.exe /factory,{75dff2b7-6936-4c06-a8bb-676a7b00b24b}`.

## 2. Transactional `RestoreJournal` & Isolated Panic Escape Hatch (`Ctrl + Shift + Alt + R`)
- Before **any** Windows UI mutation, `halcyon-win11::restore_journal` atomically writes `%APPDATA%\Halcyon\restore-journal.json` (or `./config/restore-journal.json` in portable mode) capturing original taskbar visibility, original workarea rects per monitor, and original `Winlogon\Shell`.
- On startup, if `active_session == true` from an unclean crash, Halcyon detects it and offers/performs clean state reconciliation.
- An isolated Win32 message-pump thread (`panic_hotkey.rs`) registers `MOD_CONTROL | MOD_SHIFT | MOD_ALT + 'R'` via `RegisterHotKey`. Even if the main GPU thread hangs, pressing **`Ctrl + Shift + Alt + R`** immediately restores `Shell_TrayWnd` + secondary taskbars, removes AppBar reservations, restores `Winlogon\Shell` if modified, broadcasts `WM_SETTINGCHANGE`, and exits cleanly in `< 200ms`.

## 3. High-Priority Fast Boot & Multi-Monitor WorkArea
- `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` + `SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS)` at entry.
- Registers a Windows Task Scheduler `LogonTrigger` task (`RunLevel=HighestAvailable`, zero startup delay) so Halcyon appears the instant the boot splash clears.
- Uses `EnumDisplayMonitors` + `SHAppBarMessage` (`ABM_NEW` / `ABM_QUERYPOS` / `ABM_SETPOS` / `ABM_REMOVE`) to carve exact screen frame, Bar, and Dock margins on every monitor.

## 4. Precision Touchpad 3-Finger & 4-Finger Gesture Engine (Wave 3/4)
- Opts into `RegisterTouchpadCapableWindow` / `WM_INPUT` HID digitizer contact frames (`HID_USAGE_PAGE_DIGITIZER`, `ContactCount`, `X/Y` deltas) alongside optional Precision Touchpad gesture profile mapping:
  - **3-Finger Tap** -> Opens **Halcyon Command Search / Launcher** instantaneously.
  - **3-Finger Swipe Left/Right** -> Scrubs smoothly across Virtual Workspaces `1–9` with live spring velocity.
  - **3-Finger Swipe Up** -> Opens `Win+Tab` Workspace Overview.
  - **4-Finger Swipe Down** -> Drops Top Dashboard.
