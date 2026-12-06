//! Live Windows 11 Window Manager hooks (`SetWinEventHook`), atomic batch window positioning
//! (`BeginDeferWindowPos`), virtual workspace cloaking (`DWMWA_CLOAK`), and `DWMWA_BORDER_COLOR` sync.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::workarea::PixelRect;

/// Real-time OS window lifecycle & move/size event emitted by `WmEventBridge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WmOsEvent {
    WindowShown {
        hwnd_id: usize,
    },
    WindowDestroyed {
        hwnd_id: usize,
    },
    WindowForeground {
        hwnd_id: usize,
    },
    WindowMinimized {
        hwnd_id: usize,
        minimized: bool,
    },
    MoveSizeStart {
        hwnd_id: usize,
        ctrl_held: bool,
    },
    MoveSizeEnd {
        hwnd_id: usize,
        final_rect: PixelRect,
        ctrl_held: bool,
    },
}

/// Rich Win32 metadata snapshot for a top-level application window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowDetailedInfo {
    pub hwnd_id: usize,
    pub pid: u32,
    pub title: String,
    pub class_name: String,
    pub process_name: String,
    pub exe_path: Option<PathBuf>,
    pub rect: PixelRect,
    pub is_focused: bool,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub is_resizable: bool,
    pub is_dialog_or_popup: bool,
}

/// Direct Win32 window control operation invoked by Overview Window Inspector or keyboard shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowControlOp {
    Focus,
    Minimize,
    MaximizeRestore,
    Close,
}

/// Converts `(r, g, b)` into Win32 `COLORREF` (`0x00BBGGRR`) for `DWMWA_BORDER_COLOR`.
#[must_use]
pub const fn rgb_to_colorref(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[cfg(windows)]
struct SharedWmHookState {
    queue: Arc<Mutex<VecDeque<WmOsEvent>>>,
    ctrl_on_drag_start: Mutex<BTreeMap<usize, bool>>,
}

#[cfg(windows)]
static ACTIVE_WM_HOOK_STATE: Mutex<Option<Arc<SharedWmHookState>>> = Mutex::new(None);

/// Background Win32 `SetWinEventHook` listener capturing focus, show/destroy, minimize, and
/// `Ctrl+Drag` move/size lifecycle events without polling latency.
pub struct WmEventBridge {
    queue: Arc<Mutex<VecDeque<WmOsEvent>>>,
    thread_id: Arc<AtomicU32>,
    handle: Option<JoinHandle<()>>,
}

impl WmEventBridge {
    /// Spawns the dedicated `SetWinEventHook` message-pump thread.
    #[must_use]
    pub fn spawn() -> Self {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let thread_id = Arc::new(AtomicU32::new(0));

        #[cfg(windows)]
        let handle = {
            let q = Arc::clone(&queue);
            let tid = Arc::clone(&thread_id);
            Some(thread::spawn(move || {
                run_win_event_hook_loop(q, tid);
            }))
        };

        #[cfg(not(windows))]
        let handle = None;

        Self {
            queue,
            thread_id,
            handle,
        }
    }

    /// Drains all queued OS window manager events non-blockingly.
    pub fn drain_events(&self) -> Vec<WmOsEvent> {
        self.queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

impl Drop for WmEventBridge {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            let tid = self.thread_id.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: Signals the dedicated WinEvent hook message loop to unhook and exit cleanly.
                unsafe {
                    PostThreadMessageW(tid, WM_QUIT, 0, 0);
                }
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            if let Ok(mut slot) = ACTIVE_WM_HOOK_STATE.lock() {
                *slot = None;
            }
        }
    }
}

#[cfg(windows)]
fn run_win_event_hook_loop(queue: Arc<Mutex<VecDeque<WmOsEvent>>>, thread_id: Arc<AtomicU32>) {
    use std::mem::zeroed;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE,
        EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, MSG, WINEVENT_OUTOFCONTEXT,
        WINEVENT_SKIPOWNPROCESS,
    };

    let state = Arc::new(SharedWmHookState {
        queue,
        ctrl_on_drag_start: Mutex::new(BTreeMap::new()),
    });
    if let Ok(mut slot) = ACTIVE_WM_HOOK_STATE.lock() {
        *slot = Some(state);
    }

    // SAFETY: Installs out-of-context WinEvent hooks on this dedicated message-pump thread and unhooks before exit.
    unsafe {
        thread_id.store(GetCurrentThreadId(), Ordering::SeqCst);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hook_sys = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MINIMIZEEND,
            null_mut(),
            Some(win_event_proc),
            0,
            0,
            flags,
        );
        let hook_obj = SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_HIDE,
            null_mut(),
            Some(win_event_proc),
            0,
            0,
            flags,
        );
        if hook_sys.is_null() && hook_obj.is_null() {
            warn!("SetWinEventHook failed — WM will fall back to periodic enumeration");
            return;
        }
        info!("Win32 SetWinEventHook Hybrid WM event bridge active");

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !hook_sys.is_null() {
            UnhookWinEvent(hook_sys);
        }
        if !hook_obj.is_null() {
            UnhookWinEvent(hook_obj);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn win_event_proc(
    _hook: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    hwnd: windows_sys::Win32::Foundation::HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW,
        EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
        EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, OBJID_WINDOW,
    };

    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != CHILDID_SELF as i32 {
        return;
    }
    let hwnd_id = hwnd as usize;
    let Ok(guard) = ACTIVE_WM_HOOK_STATE.lock() else {
        return;
    };
    let Some(state) = guard.as_ref().cloned() else {
        return;
    };
    drop(guard);

    // SAFETY: `GetAsyncKeyState` and `GetWindowRect` are thread-safe read-only Win32 queries on valid HWND.
    let ctrl_now = (GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0;

    let maybe_ev = match event {
        EVENT_OBJECT_SHOW => Some(WmOsEvent::WindowShown { hwnd_id }),
        EVENT_OBJECT_DESTROY => Some(WmOsEvent::WindowDestroyed { hwnd_id }),
        EVENT_SYSTEM_FOREGROUND => Some(WmOsEvent::WindowForeground { hwnd_id }),
        EVENT_SYSTEM_MINIMIZESTART => Some(WmOsEvent::WindowMinimized {
            hwnd_id,
            minimized: true,
        }),
        EVENT_SYSTEM_MINIMIZEEND => Some(WmOsEvent::WindowMinimized {
            hwnd_id,
            minimized: false,
        }),
        EVENT_SYSTEM_MOVESIZESTART => {
            if let Ok(mut map) = state.ctrl_on_drag_start.lock() {
                map.insert(hwnd_id, ctrl_now);
            }
            Some(WmOsEvent::MoveSizeStart {
                hwnd_id,
                ctrl_held: ctrl_now,
            })
        }
        EVENT_SYSTEM_MOVESIZEEND => {
            let started_with_ctrl = state
                .ctrl_on_drag_start
                .lock()
                .ok()
                .and_then(|mut m| m.remove(&hwnd_id))
                .unwrap_or(false);
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // SAFETY: Valid stack RECT pointer passed to GetWindowRect.
            let ok = GetWindowRect(hwnd, &mut rc) != 0;
            if ok {
                Some(WmOsEvent::MoveSizeEnd {
                    hwnd_id,
                    final_rect: PixelRect::new(rc.left, rc.top, rc.right, rc.bottom),
                    ctrl_held: started_with_ctrl || ctrl_now,
                })
            } else {
                None
            }
        }
        _ => None,
    };

    if let Some(ev) = maybe_ev {
        if let Ok(mut q) = state.queue.lock() {
            if q.len() < 512 {
                q.push_back(ev);
            }
        }
    }
}

/// Enumerates all manageable top-level Windows 11 application windows, preserving any windows
/// that Halcyon itself cloaked on inactive virtual workspaces (`halcyon_cloaked_hwnds`).
#[must_use]
pub fn enumerate_detailed_windows(
    ignore_hwnd: usize,
    halcyon_cloaked_hwnds: &BTreeSet<usize>,
) -> Vec<WindowDetailedInfo> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetForegroundWindow};

        struct EnumCtx<'a> {
            ignore_hwnd: usize,
            fg_hwnd: usize,
            halcyon_cloaked: &'a BTreeSet<usize>,
            out: Vec<WindowDetailedInfo>,
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to stack-local `EnumCtx` valid for the duration of `EnumWindows`.
            let ctx = &mut *(lparam as *mut EnumCtx<'_>);
            let hwnd_id = hwnd as usize;
            if let Some(info) = inspect_window_inner(
                hwnd,
                ctx.ignore_hwnd,
                ctx.fg_hwnd,
                ctx.halcyon_cloaked.contains(&hwnd_id),
            ) {
                ctx.out.push(info);
            }
            1
        }

        // SAFETY: `GetForegroundWindow` and `EnumWindows` operate with valid stack callback context.
        let fg_hwnd = unsafe { GetForegroundWindow() as usize };
        let mut ctx = EnumCtx {
            ignore_hwnd,
            fg_hwnd,
            halcyon_cloaked: halcyon_cloaked_hwnds,
            out: Vec::new(),
        };
        // SAFETY: `enum_proc` reads/writes only `ctx` while `EnumWindows` runs synchronously.
        unsafe {
            EnumWindows(Some(enum_proc), &mut ctx as *mut EnumCtx<'_> as LPARAM);
        }
        ctx.out
    }

    #[cfg(not(windows))]
    {
        let _ = (ignore_hwnd, halcyon_cloaked_hwnds);
        Vec::new()
    }
}

/// Inspects a single HWND for manageability and full metadata (title, class, PID, `.exe` path).
#[must_use]
pub fn inspect_manageable_window(
    hwnd_id: usize,
    ignore_hwnd: usize,
    allow_halcyon_cloaked: bool,
) -> Option<WindowDetailedInfo> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow};
        if hwnd_id == 0 || hwnd_id == ignore_hwnd {
            return None;
        }
        let hwnd = hwnd_id as HWND;
        // SAFETY: `IsWindow` and `GetForegroundWindow` safely validate raw window handle before inspection.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return None;
            }
            let fg = GetForegroundWindow() as usize;
            inspect_window_inner(hwnd, ignore_hwnd, fg, allow_halcyon_cloaked)
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (hwnd_id, ignore_hwnd, allow_halcyon_cloaked);
        None
    }
}

#[cfg(windows)]
fn inspect_window_inner(
    hwnd: windows_sys::Win32::Foundation::HWND,
    ignore_hwnd: usize,
    fg_hwnd: usize,
    allow_halcyon_cloaked: bool,
) -> Option<WindowDetailedInfo> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, GWL_EXSTYLE,
        GWL_STYLE, GW_OWNER, WS_CHILD, WS_EX_DLGMODALFRAME, WS_EX_TOOLWINDOW, WS_POPUP,
        WS_THICKFRAME,
    };

    let hwnd_id = hwnd as usize;
    if hwnd_id == 0 || hwnd_id == ignore_hwnd {
        return None;
    }

    // SAFETY: All Win32 queries below operate on a live enumerated HWND with stack-allocated buffers.
    unsafe {
        if IsWindowVisible(hwnd) == 0 && !allow_halcyon_cloaked {
            return None;
        }

        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_CHILD) != 0 || (ex_style & WS_EX_TOOLWINDOW) != 0 {
            return None;
        }

        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        );
        if cloaked != 0 && !allow_halcyon_cloaked {
            return None;
        }

        let title_len = GetWindowTextLengthW(hwnd);
        if title_len <= 0 {
            return None;
        }
        let mut title_buf = vec![0u16; (title_len + 1) as usize];
        let written = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        let title = String::from_utf16_lossy(&title_buf[..written.max(0) as usize]);
        if title.trim().is_empty()
            || title == "Program Manager"
            || title == "Windows Input Experience"
            || title == "Halcyon Desktop Shell"
        {
            return None;
        }

        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        let class_name = String::from_utf16_lossy(&cls_buf[..cls_len.max(0) as usize]);
        if matches!(
            class_name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "HalcyonOverlayWindow"
        ) {
            return None;
        }

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rc) == 0 {
            return None;
        }
        if (rc.right - rc.left) < 48 || (rc.bottom - rc.top) < 48 {
            return None;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut exe_path: Option<PathBuf> = None;
        let mut process_name = class_name.clone();
        if pid != 0 {
            let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !hproc.is_null() {
                let mut path_buf = vec![0u16; 512];
                let mut path_len = path_buf.len() as u32;
                if QueryFullProcessImageNameW(hproc, 0, path_buf.as_mut_ptr(), &mut path_len) != 0
                    && path_len > 0
                {
                    let p = PathBuf::from(String::from_utf16_lossy(&path_buf[..path_len as usize]));
                    if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                        process_name = fname.to_string();
                    }
                    exe_path = Some(p);
                }
                CloseHandle(hproc);
            }
        }

        let has_owner = !GetWindow(hwnd, GW_OWNER).is_null();
        let is_dialog_or_popup =
            has_owner || (ex_style & WS_EX_DLGMODALFRAME) != 0 || (style & WS_POPUP) != 0;
        let is_resizable = (style & WS_THICKFRAME) != 0;

        Some(WindowDetailedInfo {
            hwnd_id,
            pid,
            title,
            class_name,
            process_name,
            exe_path,
            rect: PixelRect::new(rc.left, rc.top, rc.right, rc.bottom),
            is_focused: hwnd_id == fg_hwnd,
            is_minimized: IsIconic(hwnd) != 0,
            is_maximized: IsZoomed(hwnd) != 0,
            is_resizable,
            is_dialog_or_popup,
        })
    }
}

/// Atomically repositions a batch of windows using `BeginDeferWindowPos` / `DeferWindowPos` /
/// `EndDeferWindowPos`, skipping windows that already match their target rectangle within `2px`.
pub fn apply_window_geometries_batch(updates: &[(usize, PixelRect)]) -> usize {
    #[cfg(windows)]
    {
        use std::ptr::null_mut;
        use windows_sys::Win32::Foundation::{HWND, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetWindowRect, IsIconic,
            IsWindow, IsZoomed, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE,
        };

        let mut to_move: Vec<(HWND, PixelRect)> = Vec::new();
        // SAFETY: Validates each HWND and compares current geometry before batching moves.
        unsafe {
            for &(hwnd_id, target) in updates {
                if hwnd_id == 0 || target.width() < 64 || target.height() < 64 {
                    continue;
                }
                let hwnd = hwnd_id as HWND;
                if IsWindow(hwnd) == 0 || IsIconic(hwnd) != 0 {
                    continue;
                }
                if IsZoomed(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                let mut cur = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetWindowRect(hwnd, &mut cur) != 0 {
                    let close_enough = (cur.left - target.left).abs() <= 2
                        && (cur.top - target.top).abs() <= 2
                        && (cur.right - target.right).abs() <= 2
                        && (cur.bottom - target.bottom).abs() <= 2;
                    if close_enough {
                        continue;
                    }
                }
                to_move.push((hwnd, target));
            }

            if to_move.is_empty() {
                return 0;
            }

            let mut hdwp = BeginDeferWindowPos(to_move.len() as i32);
            if hdwp.is_null() {
                return 0;
            }
            let mut count = 0usize;
            for (hwnd, target) in to_move {
                let next = DeferWindowPos(
                    hdwp,
                    hwnd,
                    null_mut(),
                    target.left,
                    target.top,
                    target.width(),
                    target.height(),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                if next.is_null() {
                    return count;
                }
                hdwp = next;
                count += 1;
            }
            EndDeferWindowPos(hdwp);
            count
        }
    }

    #[cfg(not(windows))]
    {
        let _ = updates;
        0
    }
}

/// Cloaks or uncloaks a user window for virtual workspace switching via `DWMWA_CLOAK`.
pub fn set_window_workspace_cloaked(hwnd_id: usize, cloaked: bool) -> bool {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

        if hwnd_id == 0 {
            return false;
        }
        let hwnd = hwnd_id as HWND;
        let val: u32 = u32::from(cloaked);
        // SAFETY: Validates HWND before updating its DWM cloak attribute.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return false;
            }
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK as u32,
                &val as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            ) == 0
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (hwnd_id, cloaked);
        false
    }
}

/// Syncs Windows 11 active window border glow (`DWMWA_BORDER_COLOR`) and rounded corners (`DWMWCP_ROUND`).
/// Passing `border_colorref = None` resets the border back to Windows 11 default (`0xFFFFFFFF`).
pub fn sync_window_dwm_chrome(hwnd_id: usize, border_colorref: Option<u32>, round_corners: bool) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

        if hwnd_id == 0 {
            return;
        }
        let hwnd = hwnd_id as HWND;
        let color_val: u32 = border_colorref.unwrap_or(0xFFFF_FFFF);
        // SAFETY: Validates HWND before writing DWM border color & corner preference attributes.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return;
            }
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                &color_val as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
            if round_corners {
                let pref: i32 = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    &pref as *const i32 as *const c_void,
                    size_of::<i32>() as u32,
                );
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (hwnd_id, border_colorref, round_corners);
    }
}

/// Performs a safe, non-destructive window control command (`Focus`, `Minimize`, `MaximizeRestore`, `Close`).
pub fn perform_window_control(hwnd_id: usize, op: WindowControlOp) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, IsWindow, IsZoomed, PostMessageW, SetForegroundWindow, ShowWindow,
            SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_CLOSE,
        };

        if hwnd_id == 0 {
            return false;
        }
        let hwnd = hwnd_id as HWND;
        // SAFETY: Validates HWND before invoking standard non-destructive Win32 window messages.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return false;
            }
            match op {
                WindowControlOp::Focus => {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd) != 0
                }
                WindowControlOp::Minimize => ShowWindow(hwnd, SW_MINIMIZE) != 0,
                WindowControlOp::MaximizeRestore => {
                    if IsZoomed(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE) != 0
                    } else {
                        ShowWindow(hwnd, SW_MAXIMIZE) != 0
                    }
                }
                WindowControlOp::Close => PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0,
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (hwnd_id, op);
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn encodes_win32_colorref_bgr_order() {
        assert_eq!(rgb_to_colorref(0x12, 0x34, 0x56), 0x0056_3412);
    }
}
