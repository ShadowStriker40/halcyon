//! Native Windows 11 resizable DX12 desktop window (`HalcyonStudioWnd`) for Halcyon Studio
//! (`halcyon.exe`), plus safe daemon lifecycle, single-instance focus, and console-attachment helpers.

use std::collections::VecDeque;
use std::num::NonZeroIsize;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use wgpu::rwh::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};

use crate::error::Win11Error;
use crate::overlay_window::{ModifiersState, PointerButton};

/// Win32 window class name for the Halcyon Studio control center (`halcyon.exe`).
pub const STUDIO_WINDOW_CLASS: &str = "HalcyonStudioWnd";

/// Safe, platform-independent UI events pumped from `StudioWindow`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum StudioWindowEvent {
    PointerMove {
        x: f32,
        y: f32,
    },
    PointerLeave,
    PointerButton {
        x: f32,
        y: f32,
        button: PointerButton,
        pressed: bool,
        modifiers: ModifiersState,
    },
    MouseWheel {
        x: f32,
        y: f32,
        delta_y: f32,
    },
    KeyInput {
        vk: u16,
        pressed: bool,
        modifiers: ModifiersState,
    },
    TextChar(char),
    Resized {
        width: u32,
        height: u32,
        dpi_scale: f32,
    },
    CloseRequested,
}

#[cfg(windows)]
struct StudioWndProcContext {
    events: Arc<Mutex<VecDeque<StudioWindowEvent>>>,
    client_size: Arc<RwLock<(u32, u32)>>,
    dpi_scale: Arc<RwLock<f32>>,
}

/// Resizable native Windows 11 DX12 application window with immersive dark DWM chrome.
///
/// Implements `HasWindowHandle` + `HasDisplayHandle` (`Send + Sync`) so `halcyon-studio`
/// can bind `ShellCompositor` without any `unsafe` code outside `halcyon-win11`.
pub struct StudioWindow {
    hwnd_raw: usize,
    hinstance_raw: usize,
    client_size: Arc<RwLock<(u32, u32)>>,
    dpi_scale: Arc<RwLock<f32>>,
    events: Arc<Mutex<VecDeque<StudioWindowEvent>>>,
    #[cfg(windows)]
    ctx_ptr: usize,
}

// SAFETY: `StudioWindow` owns an immutable Win32 HWND valid until `Drop`; shared state
// (`client_size`, `dpi_scale`, `events`) is lock-guarded, and DXGI HWND swapchain binding is safe.
unsafe impl Send for StudioWindow {}
// SAFETY: See `Send` invariant above; all interior fields are lock-synchronized.
unsafe impl Sync for StudioWindow {}

impl StudioWindow {
    /// Creates a centered, DPI-aware, resizable native Windows 11 window for Halcyon Studio.
    pub fn create(
        title: &str,
        logical_width: u32,
        logical_height: u32,
    ) -> Result<Arc<Self>, Win11Error> {
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let client_size = Arc::new(RwLock::new((
            logical_width.max(320),
            logical_height.max(240),
        )));
        let dpi_scale = Arc::new(RwLock::new(1.0_f32));

        #[cfg(windows)]
        {
            create_win32_studio_window(
                title,
                logical_width,
                logical_height,
                events,
                client_size,
                dpi_scale,
            )
        }

        #[cfg(not(windows))]
        {
            let _ = title;
            Ok(Arc::new(Self {
                hwnd_raw: 0,
                hinstance_raw: 0,
                client_size,
                dpi_scale,
                events,
            }))
        }
    }

    /// Synchronizes Windows 11 DWM immersive dark mode, rounded corners, caption bar color,
    /// caption text color, and outer window border tint with the active `HalcyonPalette`.
    pub fn sync_dwm_theme(
        &self,
        dark_mode: bool,
        caption_colorref: u32,
        text_colorref: u32,
        border_colorref: u32,
    ) {
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            use std::mem::size_of;
            use windows_sys::Win32::Foundation::HWND;
            use windows_sys::Win32::Graphics::Dwm::{
                DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
                DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            };

            if self.hwnd_raw == 0 {
                return;
            }
            let hwnd = self.hwnd_raw as HWND;
            let dark_val: i32 = i32::from(dark_mode);
            let corner_pref: i32 = DWMWCP_ROUND;
            // SAFETY: Applies standard Windows 11 DWM visual attributes to our owned `StudioWindow` HWND.
            unsafe {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    &dark_val as *const i32 as *const c_void,
                    size_of::<i32>() as u32,
                );
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    &corner_pref as *const i32 as *const c_void,
                    size_of::<i32>() as u32,
                );
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_CAPTION_COLOR as u32,
                    &caption_colorref as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                );
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_TEXT_COLOR as u32,
                    &text_colorref as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                );
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_BORDER_COLOR as u32,
                    &border_colorref as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                );
            }
        }

        #[cfg(not(windows))]
        {
            let _ = (dark_mode, caption_colorref, text_colorref, border_colorref);
        }
    }

    /// Drains pending Win32 messages non-blockingly and returns typed `StudioWindowEvent`s.
    pub fn pump_events(&self) -> Vec<StudioWindowEvent> {
        #[cfg(windows)]
        {
            use std::mem::zeroed;
            use std::ptr::null_mut;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
            };
            // SAFETY: Standard non-blocking Win32 message pump on the GUI thread.
            unsafe {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        self.events
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    /// Returns the window's live physical client area dimensions `(width, height)`.
    #[must_use]
    pub fn client_size(&self) -> (u32, u32) {
        self.client_size.read().map(|s| *s).unwrap_or((1240, 820))
    }

    /// Returns the active DPI scale factor (`1.0` = 96 DPI).
    #[must_use]
    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale.read().map(|d| *d).unwrap_or(1.0)
    }

    /// Returns the raw numeric HWND identifier.
    #[must_use]
    pub const fn hwnd_id(&self) -> usize {
        self.hwnd_raw
    }
}

impl HasWindowHandle for StudioWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let Some(nz_hwnd) = NonZeroIsize::new(self.hwnd_raw as isize) else {
            return Err(HandleError::Unavailable);
        };
        let mut handle = Win32WindowHandle::new(nz_hwnd);
        handle.hinstance = NonZeroIsize::new(self.hinstance_raw as isize);
        // SAFETY: `self.hwnd_raw` and `self.hinstance_raw` remain valid until `StudioWindow::drop`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

impl HasDisplayHandle for StudioWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let handle = WindowsDisplayHandle::new();
        // SAFETY: `WindowsDisplayHandle` holds no raw pointers and is always valid on Windows.
        Ok(unsafe { DisplayHandle::borrow_raw(RawDisplayHandle::Windows(handle)) })
    }
}

impl Drop for StudioWindow {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::HWND;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DestroyWindow, SetWindowLongPtrW, GWLP_USERDATA,
            };
            if self.hwnd_raw != 0 {
                let hwnd = self.hwnd_raw as HWND;
                // SAFETY: Detaches `GWLP_USERDATA` before destroying our owned Studio HWND.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    DestroyWindow(hwnd);
                }
            }
            if self.ctx_ptr != 0 {
                // SAFETY: Reclaims `StudioWndProcContext` allocated via `Box::into_raw` after detachment.
                unsafe {
                    drop(Box::from_raw(self.ctx_ptr as *mut StudioWndProcContext));
                }
            }
        }
    }
}

/// Attaches stdout/stderr to the parent terminal console when a GUI-subsystem binary is invoked
/// with CLI arguments without piped stdout redirection (so Explorer double-clicks open zero
/// black console window while terminal CLI commands still display output).
pub fn attach_parent_console_if_needed() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Console::{
            AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        };

        if std::env::args_os().len() <= 1 {
            return;
        }
        // SAFETY: Inspects current stdout handle; only attaches parent console when stdout is unredirected.
        unsafe {
            let cur = GetStdHandle(STD_OUTPUT_HANDLE);
            if cur.is_null() || cur == INVALID_HANDLE_VALUE {
                let _ = AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }
    }
}

/// If a Halcyon Studio window is already open, restores and focuses it, returning `true`.
#[must_use]
pub fn focus_existing_studio_window() -> bool {
    #[cfg(windows)]
    {
        use std::ptr::null;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
        };

        let class_w: Vec<u16> = format!("{STUDIO_WINDOW_CLASS}\0").encode_utf16().collect();
        // SAFETY: Queries existing top-level window by valid null-terminated UTF-16 class name.
        unsafe {
            let hwnd = FindWindowW(class_w.as_ptr(), null());
            if hwnd.is_null() {
                return false;
            }
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
            true
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Returns `true` when `halcyon-shell.exe`'s live overlay window (`HalcyonLiquidOverlayWnd`) is active.
#[must_use]
pub fn is_halcyon_shell_running() -> bool {
    #[cfg(windows)]
    {
        use std::ptr::null;
        use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

        let class_w: Vec<u16> = "HalcyonLiquidOverlayWnd\0".encode_utf16().collect();
        // SAFETY: Read-only Win32 class lookup using valid null-terminated UTF-16 slice.
        unsafe { !FindWindowW(class_w.as_ptr(), null()).is_null() }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Posts `WM_CLOSE` to an active `halcyon-shell.exe` overlay window so it cleanly restores
/// stock Windows 11 chrome and exits.
pub fn request_halcyon_shell_stop() -> bool {
    #[cfg(windows)]
    {
        use std::ptr::null;
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

        let class_w: Vec<u16> = "HalcyonLiquidOverlayWnd\0".encode_utf16().collect();
        // SAFETY: Finds our overlay HWND and posts non-destructive `WM_CLOSE` for graceful teardown.
        unsafe {
            let hwnd = FindWindowW(class_w.as_ptr(), null());
            if hwnd.is_null() {
                return false;
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Spawns `halcyon-shell.exe --enable` detached with zero console window (`CREATE_NO_WINDOW`).
pub fn spawn_halcyon_shell_daemon(
    shell_exe: &Path,
    portable: bool,
    lock_immediately: bool,
) -> Result<u32, Win11Error> {
    if !shell_exe.is_file() {
        return Err(Win11Error::MissingShellExecutable(shell_exe.to_path_buf()));
    }
    let mut cmd = std::process::Command::new(shell_exe);
    cmd.arg("--enable");
    if portable {
        cmd.arg("--portable");
    }
    if lock_immediately {
        cmd.arg("--lock");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    let child = cmd.spawn().map_err(|err| Win11Error::CommandFailed {
        program: shell_exe.display().to_string(),
        detail: err.to_string(),
    })?;
    Ok(child.id())
}

/// Focuses an existing Halcyon Studio window or launches `halcyon.exe` with zero console window.
pub fn spawn_halcyon_studio_app(studio_exe: &Path, portable: bool) -> Result<u32, Win11Error> {
    if focus_existing_studio_window() {
        return Ok(0);
    }
    let mut cmd = std::process::Command::new(studio_exe);
    if portable {
        cmd.arg("--portable");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd.spawn().map_err(|err| Win11Error::CommandFailed {
        program: studio_exe.display().to_string(),
        detail: err.to_string(),
    })?;
    Ok(child.id())
}

/// Checks whether the `HalcyonDesktopShellBoot` logon task is currently registered in Task Scheduler.
#[must_use]
pub fn is_boot_task_registered() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("schtasks.exe")
            .args(["/Query", "/TN", crate::priority_boot::BOOT_TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn create_win32_studio_window(
    title: &str,
    logical_width: u32,
    logical_height: u32,
    events: Arc<Mutex<VecDeque<StudioWindowEvent>>>,
    client_size: Arc<RwLock<(u32, u32)>>,
    dpi_scale: Arc<RwLock<f32>>,
) -> Result<Arc<StudioWindow>, Win11Error> {
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use std::sync::Once;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, GetClientRect, LoadCursorW, RegisterClassExW, SetWindowLongPtrW,
        ShowWindow, GWLP_USERDATA, IDC_ARROW, SW_SHOW, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
        WS_VISIBLE,
    };

    static REGISTER_STUDIO_ONCE: Once = Once::new();
    let class_name: Vec<u16> = format!("{STUDIO_WINDOW_CLASS}\0").encode_utf16().collect();
    let title_w: Vec<u16> = format!("{title}\0").encode_utf16().collect();

    // SAFETY: Retrieves current executable HINSTANCE for Win32 class and window creation.
    let hinstance = unsafe { GetModuleHandleW(null_mut()) };

    REGISTER_STUDIO_ONCE.call_once(|| {
        // SAFETY: Registers `HalcyonStudioWnd` class once with valid UTF-16 name and standard arrow cursor.
        unsafe {
            let mut wc: WNDCLASSEXW = zeroed();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(studio_wnd_proc);
            wc.hInstance = hinstance;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            let atom = RegisterClassExW(&wc);
            if atom == 0 {
                warn!("RegisterClassExW returned 0 for HalcyonStudioWnd (may already exist)");
            }
        }
    });

    let monitors = crate::workarea::enumerate_monitors();
    let primary_wa = monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first())
        .map(|m| m.work_area)
        .unwrap_or_else(|| crate::workarea::PixelRect::new(0, 0, 1920, 1080));

    let init_w = (logical_width as i32).min((primary_wa.width() - 60).max(920));
    let init_h = (logical_height as i32).min((primary_wa.height() - 60).max(620));
    let pos_x = primary_wa.left + ((primary_wa.width() - init_w).max(0) / 2);
    let pos_y = primary_wa.top + ((primary_wa.height() - init_h).max(0) / 2);

    // SAFETY: Creates a standard resizable Windows 11 desktop application window centered on primary monitor.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            pos_x,
            pos_y,
            init_w,
            init_h,
            null_mut(),
            null_mut(),
            hinstance,
            null_mut(),
        )
    };

    if hwnd.is_null() {
        return Err(Win11Error::Win32 {
            api: "CreateWindowExW(HalcyonStudioWnd)",
            code: 1,
        });
    }

    // SAFETY: Reads Per-Monitor DPI and initial client area rectangle of our newly created Studio HWND.
    let (scale, cw, ch) = unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let s = if dpi > 0 {
            (dpi as f32 / 96.0).clamp(1.0, 4.0)
        } else {
            1.0
        };
        let mut rc: RECT = zeroed();
        let _ = GetClientRect(hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;
        (s, w, h)
    };

    if let Ok(mut d) = dpi_scale.write() {
        *d = scale;
    }
    if let Ok(mut sz) = client_size.write() {
        *sz = (cw, ch);
    }

    let ctx = Box::new(StudioWndProcContext {
        events: Arc::clone(&events),
        client_size: Arc::clone(&client_size),
        dpi_scale: Arc::clone(&dpi_scale),
    });
    let ctx_ptr = Box::into_raw(ctx) as usize;

    // SAFETY: Stores `StudioWndProcContext` in `GWLP_USERDATA` and displays the window.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);
        ShowWindow(hwnd, SW_SHOW);
    }

    let win = Arc::new(StudioWindow {
        hwnd_raw: hwnd as usize,
        hinstance_raw: hinstance as usize,
        client_size,
        dpi_scale,
        events,
        ctx_ptr,
    });
    // Default Liquid Quartz obsidian dark caption & frost text immediately upon creation.
    win.sync_dwm_theme(
        true,
        crate::wm_hooks::rgb_to_colorref(11, 14, 20),
        crate::wm_hooks::rgb_to_colorref(237, 242, 248),
        crate::wm_hooks::rgb_to_colorref(42, 52, 71),
    );

    info!(
        hwnd = hwnd as usize,
        client_w = cw,
        client_h = ch,
        dpi_scale = scale,
        "created Halcyon Studio DX12 window"
    );
    Ok(win)
}

#[cfg(windows)]
unsafe extern "system" fn studio_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetWindowLongPtrW, SetWindowPos, GWLP_USERDATA, MINMAXINFO, SWP_NOACTIVATE,
        SWP_NOZORDER, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KEYUP,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
        WM_SIZE, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    let raw_ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw_ctx == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &*(raw_ctx as *const StudioWndProcContext);

    let unpack_xy = |lp: isize| -> (f32, f32) {
        let x = ((lp & 0xFFFF) as u16 as i16) as f32;
        let y = (((lp >> 16) & 0xFFFF) as u16 as i16) as f32;
        (x, y)
    };

    let read_mods = || -> ModifiersState {
        ModifiersState {
            ctrl: (GetKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0,
            shift: (GetKeyState(i32::from(VK_SHIFT)) as u16 & 0x8000) != 0,
            alt: (GetKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0,
            win: ((GetKeyState(i32::from(VK_LWIN)) | GetKeyState(i32::from(VK_RWIN))) as u16
                & 0x8000)
                != 0,
        }
    };

    match msg {
        WM_GETMINMAXINFO => {
            if lparam != 0 {
                let mmi = &mut *(lparam as *mut MINMAXINFO);
                let scale = ctx.dpi_scale.read().map(|d| *d).unwrap_or(1.0);
                mmi.ptMinTrackSize.x = (920.0 * scale).round() as i32;
                mmi.ptMinTrackSize.y = (620.0 * scale).round() as i32;
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_xy(lparam);
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(StudioWindowEvent::PointerMove { x, y });
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP => {
            let (x, y) = unpack_xy(lparam);
            let (button, pressed) = match msg {
                WM_LBUTTONDOWN => {
                    SetCapture(hwnd);
                    (PointerButton::Left, true)
                }
                WM_LBUTTONUP => {
                    ReleaseCapture();
                    (PointerButton::Left, false)
                }
                WM_RBUTTONDOWN => (PointerButton::Right, true),
                _ => (PointerButton::Right, false),
            };
            let modifiers = read_mods();
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(StudioWindowEvent::PointerButton {
                    x,
                    y,
                    button,
                    pressed,
                    modifiers,
                });
            }
            0
        }
        WM_MOUSEWHEEL => {
            let sx = ((lparam & 0xFFFF) as u16 as i16) as i32;
            let sy = (((lparam >> 16) & 0xFFFF) as u16 as i16) as i32;
            let mut pt = POINT { x: sx, y: sy };
            ScreenToClient(hwnd, &mut pt);
            let delta_y = (((wparam >> 16) & 0xFFFF) as u16 as i16) as f32 / 120.0;
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(StudioWindowEvent::MouseWheel {
                    x: pt.x as f32,
                    y: pt.y as f32,
                    delta_y,
                });
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let vk = (wparam & 0xFFFF) as u16;
            let modifiers = read_mods();
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(StudioWindowEvent::KeyInput {
                    vk,
                    pressed,
                    modifiers,
                });
            }
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                if !ch.is_control() {
                    if let Ok(mut q) = ctx.events.lock() {
                        q.push_back(StudioWindowEvent::TextChar(ch));
                    }
                }
            }
            0
        }
        WM_SIZE => {
            let w = (lparam & 0xFFFF) as u32;
            let h = ((lparam >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                if let Ok(mut sz) = ctx.client_size.write() {
                    *sz = (w, h);
                }
                let dpi = ctx.dpi_scale.read().map(|d| *d).unwrap_or(1.0);
                if let Ok(mut q) = ctx.events.lock() {
                    q.push_back(StudioWindowEvent::Resized {
                        width: w,
                        height: h,
                        dpi_scale: dpi,
                    });
                }
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            let scale = if new_dpi > 0 {
                (new_dpi as f32 / 96.0).clamp(1.0, 4.0)
            } else {
                1.0
            };
            if let Ok(mut d) = ctx.dpi_scale.write() {
                *d = scale;
            }
            if lparam != 0 {
                let suggested = &*(lparam as *const RECT);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    (suggested.right - suggested.left).max(1),
                    (suggested.bottom - suggested.top).max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let (w, h) = ctx.client_size.read().map(|s| *s).unwrap_or((1240, 820));
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(StudioWindowEvent::Resized {
                    width: w,
                    height: h,
                    dpi_scale: scale,
                });
            }
            0
        }
        WM_CLOSE => {
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(StudioWindowEvent::CloseRequested);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
