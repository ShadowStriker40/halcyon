//! Low-level `WH_KEYBOARD_LL` global shell hotkey interceptor with solo `Win` key masking
//! and non-negotiable pass-through protection for the `Ctrl + Shift + Alt + R` Panic Watchdog.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use halcyon_config::ShortcutsConfig;

/// Directional focus navigation direction emitted by global WM shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WmHotkeyDirection {
    Left,
    Right,
    Up,
    Down,
}

/// High-level shell shortcut action emitted by `GlobalInputHook`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlobalHotkeyAction {
    ToggleLauncher,
    OpenSearch,
    ToggleDashboard,
    OpenClipboard,
    OpenEmoji,
    OpenWallpaperSwitcher,
    ToggleSidebar,
    ToggleUtilities,
    ToggleOverview,
    SwitchWorkspace(u8),
    MoveWindowToWorkspace(u8),
    ToggleFocusedFloat,
    FocusWindowDirection(WmHotkeyDirection),
    TriggerScreenshot,
    TriggerOcrCapture,
    TriggerVisualLens,
    TriggerColorPicker,
    ToggleScreenRecord,
    LockScreen,
    VolumeChanged,
    MediaKeyPressed,
    CapsLockToggled,
}

/// Parsed keyboard shortcut chord (`Modifiers + VK code`) derived from `ShortcutsConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyChord {
    pub win: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub vk: u16,
}

impl KeyChord {
    /// Parses a human-readable shortcut string (e.g., `"Win+S"`, `"Win+Shift+V"`, `"Win+Tab"`).
    #[must_use]
    pub fn parse(spec: &str) -> Option<Self> {
        let mut chord = Self {
            win: false,
            ctrl: false,
            shift: false,
            alt: false,
            vk: 0,
        };
        for raw in spec.split('+') {
            let tok = raw.trim().to_ascii_lowercase();
            match tok.as_str() {
                "win" | "super" | "meta" => chord.win = true,
                "ctrl" | "control" => chord.ctrl = true,
                "shift" => chord.shift = true,
                "alt" => chord.alt = true,
                "tab" => chord.vk = 0x09,
                "space" => chord.vk = 0x20,
                "enter" | "return" => chord.vk = 0x0D,
                "esc" | "escape" => chord.vk = 0x1B,
                "left" => chord.vk = 0x25,
                "up" => chord.vk = 0x26,
                "right" => chord.vk = 0x27,
                "down" => chord.vk = 0x28,
                "f1" => chord.vk = 0x70,
                "f2" => chord.vk = 0x71,
                "f3" => chord.vk = 0x72,
                "f4" => chord.vk = 0x73,
                "f5" => chord.vk = 0x74,
                "f6" => chord.vk = 0x75,
                "f7" => chord.vk = 0x76,
                "f8" => chord.vk = 0x77,
                "f9" => chord.vk = 0x78,
                "f10" => chord.vk = 0x79,
                "f11" => chord.vk = 0x7A,
                "f12" => chord.vk = 0x7B,
                "/" | "slash" => chord.vk = 0xBF,
                "." | "period" => chord.vk = 0xBE,
                other if other.len() == 1 => {
                    let b = other.as_bytes()[0].to_ascii_uppercase();
                    if b.is_ascii_alphanumeric() {
                        chord.vk = u16::from(b);
                    }
                }
                _ => {}
            }
        }
        if chord.vk == 0 {
            None
        } else {
            Some(chord)
        }
    }

    /// Returns `true` if `vk` and active modifiers exactly match this chord.
    #[must_use]
    pub const fn matches(self, vk: u16, win: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
        self.vk == vk
            && self.win == win
            && self.ctrl == ctrl
            && self.shift == shift
            && self.alt == alt
    }
}

#[derive(Debug, Clone)]
struct HookBindingTable {
    intercept_win_key: bool,
    chords: Vec<(KeyChord, GlobalHotkeyAction)>,
}

impl HookBindingTable {
    fn from_config(cfg: &ShortcutsConfig) -> Self {
        let mut chords = Vec::new();
        let pairs = [
            (cfg.search.as_str(), GlobalHotkeyAction::OpenSearch),
            (cfg.dashboard.as_str(), GlobalHotkeyAction::ToggleDashboard),
            (cfg.clipboard.as_str(), GlobalHotkeyAction::OpenClipboard),
            (cfg.emoji.as_str(), GlobalHotkeyAction::OpenEmoji),
            (
                cfg.wallpaper_switcher.as_str(),
                GlobalHotkeyAction::OpenWallpaperSwitcher,
            ),
            (cfg.sidebar.as_str(), GlobalHotkeyAction::ToggleSidebar),
            (cfg.utilities.as_str(), GlobalHotkeyAction::ToggleUtilities),
            (cfg.overview.as_str(), GlobalHotkeyAction::ToggleOverview),
            (
                cfg.toggle_float.as_str(),
                GlobalHotkeyAction::ToggleFocusedFloat,
            ),
            (
                cfg.screenshot.as_str(),
                GlobalHotkeyAction::TriggerScreenshot,
            ),
            (
                cfg.ocr_capture.as_str(),
                GlobalHotkeyAction::TriggerOcrCapture,
            ),
            (
                cfg.visual_lens.as_str(),
                GlobalHotkeyAction::TriggerVisualLens,
            ),
            (
                cfg.color_picker.as_str(),
                GlobalHotkeyAction::TriggerColorPicker,
            ),
            (
                cfg.screen_record.as_str(),
                GlobalHotkeyAction::ToggleScreenRecord,
            ),
            (cfg.lock_screen.as_str(), GlobalHotkeyAction::LockScreen),
        ];
        for (spec, action) in pairs {
            if let Some(chord) = KeyChord::parse(spec) {
                chords.push((chord, action));
            }
        }
        for (vk, dir) in [
            (0x25u16, WmHotkeyDirection::Left),
            (0x26u16, WmHotkeyDirection::Up),
            (0x27u16, WmHotkeyDirection::Right),
            (0x28u16, WmHotkeyDirection::Down),
        ] {
            chords.push((
                KeyChord {
                    win: true,
                    ctrl: false,
                    shift: false,
                    alt: true,
                    vk,
                },
                GlobalHotkeyAction::FocusWindowDirection(dir),
            ));
        }
        for ws in 1..=9u8 {
            chords.push((
                KeyChord {
                    win: true,
                    ctrl: false,
                    shift: false,
                    alt: false,
                    vk: u16::from(b'0' + ws),
                },
                GlobalHotkeyAction::SwitchWorkspace(ws),
            ));
            chords.push((
                KeyChord {
                    win: true,
                    ctrl: false,
                    shift: true,
                    alt: false,
                    vk: u16::from(b'0' + ws),
                },
                GlobalHotkeyAction::MoveWindowToWorkspace(ws),
            ));
        }
        Self {
            intercept_win_key: cfg.intercept_win_key,
            chords,
        }
    }
}

#[cfg(windows)]
struct SharedHookState {
    bindings: HookBindingTable,
    queue: Arc<Mutex<VecDeque<GlobalHotkeyAction>>>,
    session_locked: Arc<AtomicBool>,
    win_solo_armed: AtomicBool,
    win_left_down: AtomicBool,
    win_right_down: AtomicBool,
}

#[cfg(windows)]
static ACTIVE_HOOK_STATE: Mutex<Option<Arc<SharedHookState>>> = Mutex::new(None);

/// Background Win32 `WH_KEYBOARD_LL` hotkey hook pumping actions into a thread-safe queue.
pub struct GlobalInputHook {
    queue: Arc<Mutex<VecDeque<GlobalHotkeyAction>>>,
    session_locked: Arc<AtomicBool>,
    thread_id: Arc<AtomicU32>,
    handle: Option<JoinHandle<()>>,
}

impl GlobalInputHook {
    /// Starts the global keyboard hook thread configured from `ShortcutsConfig`.
    #[must_use]
    pub fn spawn(shortcuts: &ShortcutsConfig) -> Self {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let session_locked = Arc::new(AtomicBool::new(false));
        let thread_id = Arc::new(AtomicU32::new(0));
        let bindings = HookBindingTable::from_config(shortcuts);

        #[cfg(windows)]
        let handle = {
            let q = Arc::clone(&queue);
            let locked = Arc::clone(&session_locked);
            let tid = Arc::clone(&thread_id);
            Some(thread::spawn(move || {
                run_keyboard_hook_loop(bindings, q, locked, tid);
            }))
        };

        #[cfg(not(windows))]
        let handle = {
            let _ = bindings;
            None
        };

        Self {
            queue,
            session_locked,
            thread_id,
            handle,
        }
    }

    /// Toggles Lock Screen hotkey isolation (blocks desktop/task switching while always preserving
    /// `Ctrl + Shift + Alt + R` Panic Restore).
    pub fn set_session_locked(&self, locked: bool) {
        self.session_locked.store(locked, Ordering::SeqCst);
    }

    /// Drains all newly intercepted global shortcut actions non-blockingly.
    pub fn drain_actions(&self) -> Vec<GlobalHotkeyAction> {
        self.queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

impl Drop for GlobalInputHook {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            let tid = self.thread_id.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: Signals the dedicated hook thread message loop to unhook and exit.
                unsafe {
                    PostThreadMessageW(tid, WM_QUIT, 0, 0);
                }
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            if let Ok(mut slot) = ACTIVE_HOOK_STATE.lock() {
                *slot = None;
            }
        }
    }
}

#[cfg(windows)]
fn run_keyboard_hook_loop(
    bindings: HookBindingTable,
    queue: Arc<Mutex<VecDeque<GlobalHotkeyAction>>>,
    session_locked: Arc<AtomicBool>,
    thread_id: Arc<AtomicU32>,
) {
    use std::mem::zeroed;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        MSG, WH_KEYBOARD_LL,
    };

    let state = Arc::new(SharedHookState {
        bindings,
        queue,
        session_locked,
        win_solo_armed: AtomicBool::new(false),
        win_left_down: AtomicBool::new(false),
        win_right_down: AtomicBool::new(false),
    });

    if let Ok(mut slot) = ACTIVE_HOOK_STATE.lock() {
        *slot = Some(state);
    }

    // SAFETY: Records thread id, installs process `WH_KEYBOARD_LL` hook, and runs its message pump.
    unsafe {
        thread_id.store(GetCurrentThreadId(), Ordering::SeqCst);
        let hmod = GetModuleHandleW(null_mut());
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), hmod, 0);
        if hook.is_null() {
            warn!("SetWindowsHookExW(WH_KEYBOARD_LL) failed — global shortcuts inactive");
            return;
        }
        info!("Global WH_KEYBOARD_LL shortcut hook active (Ctrl+Shift+Alt+R always protected)");

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnhookWindowsHookEx(hook);
    }
}

#[cfg(windows)]
unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, GetAsyncKeyState, KEYEVENTF_KEYUP, VK_CAPITAL, VK_CONTROL, VK_LWIN,
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MENU, VK_RWIN, VK_SHIFT,
        VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    };

    if code < 0 || lparam == 0 {
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    let kb = &*(lparam as *const KBDLLHOOKSTRUCT);

    // Ignore our own synthetic VK_NONAME mask pulses and injected accessibility events.
    if (kb.flags & LLKHF_INJECTED) != 0 {
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    let vk = kb.vkCode as u16;
    let ctrl = (GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0;
    let shift = (GetAsyncKeyState(i32::from(VK_SHIFT)) as u16 & 0x8000) != 0;
    let alt = (GetAsyncKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0;

    // NON-NEGOTIABLE SAFETY INVARIANT: Never swallow or delay Ctrl + Shift + Alt + R Panic Restore.
    if ctrl && shift && alt && vk == u16::from(b'R') {
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    let Some(state) = ACTIVE_HOOK_STATE
        .try_lock()
        .ok()
        .and_then(|g| g.as_ref().cloned())
    else {
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    };

    let msg = wparam as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

    // While Halcyon's 3-Column Lock Screen is active, block desktop/task-switching chords
    // (Ctrl + Shift + Alt + R Panic Restore has already passed through unconditionally above).
    if state.session_locked.load(Ordering::Relaxed) {
        let is_win_key = vk == VK_LWIN || vk == VK_RWIN;
        let is_task_switch =
            (alt && (vk == 0x09 || vk == 0x1B || vk == 0x73)) || (ctrl && vk == 0x1B) || is_win_key;
        if is_task_switch {
            return 1;
        }
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    // Track left/right Windows key state for solo-tap masking without breaking Win+E / Win+R.
    if vk == VK_LWIN || vk == VK_RWIN {
        if is_down {
            let was_down = state.win_left_down.load(Ordering::Relaxed)
                || state.win_right_down.load(Ordering::Relaxed);
            if vk == VK_LWIN {
                state.win_left_down.store(true, Ordering::Relaxed);
            } else {
                state.win_right_down.store(true, Ordering::Relaxed);
            }
            if !was_down && !ctrl && !shift && !alt {
                state.win_solo_armed.store(true, Ordering::Relaxed);
            }
        } else if is_up {
            if vk == VK_LWIN {
                state.win_left_down.store(false, Ordering::Relaxed);
            } else {
                state.win_right_down.store(false, Ordering::Relaxed);
            }
            if state.bindings.intercept_win_key
                && state.win_solo_armed.swap(false, Ordering::Relaxed)
            {
                // Mask solo Win release with VK_NONAME (0xFC) so stock Start Menu never pops up.
                keybd_event(0xFC, 0, 0, 0);
                keybd_event(0xFC, 0, KEYEVENTF_KEYUP, 0);
                if let Ok(mut q) = state.queue.lock() {
                    q.push_back(GlobalHotkeyAction::ToggleLauncher);
                }
            }
        }
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    let win_held =
        state.win_left_down.load(Ordering::Relaxed) || state.win_right_down.load(Ordering::Relaxed);

    if is_down {
        if win_held {
            state.win_solo_armed.store(false, Ordering::Relaxed);
        }

        // Observe hardware volume, media, and Caps Lock keys without double-stepping OS handlers.
        if matches!(vk, VK_VOLUME_UP | VK_VOLUME_DOWN | VK_VOLUME_MUTE) {
            if let Ok(mut q) = state.queue.lock() {
                q.push_back(GlobalHotkeyAction::VolumeChanged);
            }
            return CallNextHookEx(null_mut(), code, wparam, lparam);
        }
        if matches!(
            vk,
            VK_MEDIA_PLAY_PAUSE | VK_MEDIA_NEXT_TRACK | VK_MEDIA_PREV_TRACK
        ) {
            if let Ok(mut q) = state.queue.lock() {
                q.push_back(GlobalHotkeyAction::MediaKeyPressed);
            }
            return CallNextHookEx(null_mut(), code, wparam, lparam);
        }
        if vk == VK_CAPITAL {
            if let Ok(mut q) = state.queue.lock() {
                q.push_back(GlobalHotkeyAction::CapsLockToggled);
            }
            return CallNextHookEx(null_mut(), code, wparam, lparam);
        }

        // Match configured Halcyon chords (Win+S, Win+D, Win+V, Win+Shift+V, Win+X, Win+1..9, etc.).
        for &(chord, action) in &state.bindings.chords {
            if chord.matches(vk, win_held, ctrl, shift, alt) {
                if win_held {
                    keybd_event(0xFC, 0, 0, 0);
                    keybd_event(0xFC, 0, KEYEVENTF_KEYUP, 0);
                }
                if let Ok(mut q) = state.queue.lock() {
                    q.push_back(action);
                }
                return 1;
            }
        }
    }

    CallNextHookEx(null_mut(), code, wparam, lparam)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn key_chord_parser_handles_windows_shortcuts() {
        let search = KeyChord::parse("Win+S").unwrap();
        assert!(search.matches(u16::from(b'S'), true, false, false, false));
        assert!(!search.matches(u16::from(b'S'), true, false, true, false));

        let emoji = KeyChord::parse("Win+Shift+V").unwrap();
        assert!(emoji.matches(u16::from(b'V'), true, false, true, false));

        let overview = KeyChord::parse("Win+Tab").unwrap();
        assert!(overview.matches(0x09, true, false, false, false));
    }
}
