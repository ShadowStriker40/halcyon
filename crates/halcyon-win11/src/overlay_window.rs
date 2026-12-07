//! Borderless per-monitor DirectComposition transparent shell overlay window (`WS_EX_NOREDIRECTIONBITMAP`)
//! with real-time `WM_NCHITTEST` SDF click-through evaluation and safe `wgpu` surface handle bridging.

use std::collections::VecDeque;
use std::num::NonZeroIsize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use wgpu::rwh::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};

use halcyon_ui::{hit_test_point, LiquidHitScene};

use crate::error::Win11Error;
use crate::touchpad::TouchpadGesture;
#[cfg(windows)]
use crate::touchpad::TouchpadGestureRecognizer;
use crate::workarea::PixelRect;

/// Mouse button reported by `ShellInputEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

/// Active keyboard modifiers captured alongside pointer events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ModifiersState {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

/// Safe, platform-independent shell pointer and display events pumped from the Win32 overlay window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ShellInputEvent {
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
        delta_x: f32,
        delta_y: f32,
    },
    KeyInput {
        vk: u16,
        scan_code: u16,
        pressed: bool,
        modifiers: ModifiersState,
    },
    TextChar(char),
    Touchpad(TouchpadGesture),
    ClipboardUpdated,
    SessionLockChanged {
        locked: bool,
    },
    SystemResumedFromSleep,
    DpiScaleChanged {
        scale: f32,
        new_bounds: PixelRect,
    },
    DisplayTopologyChanged,
    CloseRequested,
}

#[cfg(windows)]
struct WndProcContext {
    hit_scene: Arc<RwLock<LiquidHitScene>>,
    events: Arc<Mutex<VecDeque<ShellInputEvent>>>,
    bounds: Arc<RwLock<PixelRect>>,
    dpi_scale: Arc<RwLock<f32>>,
    touchpad: Mutex<TouchpadGestureRecognizer>,
}

/// Live transparent topmost shell overlay window spanning a physical Windows 11 monitor.
///
/// Implements `HasWindowHandle` + `HasDisplayHandle` so `Arc<OverlayWindow>` can be handed
/// directly to `wgpu::Instance::create_surface` without any `unsafe` code outside `halcyon-win11`.
pub struct OverlayWindow {
    hwnd_raw: usize,
    hinstance_raw: usize,
    bounds: Arc<RwLock<PixelRect>>,
    dpi_scale: Arc<RwLock<f32>>,
    hit_scene: Arc<RwLock<LiquidHitScene>>,
    events: Arc<Mutex<VecDeque<ShellInputEvent>>>,
    keyboard_interactive: AtomicBool,
    saved_foreground_hwnd: AtomicUsize,
    #[cfg(windows)]
    ctx_ptr: usize,
}

// SAFETY: `OverlayWindow` owns an immutable Win32 HWND handle valid until `Drop`; shared mutable
// fields (`hit_scene`, `events`, `bounds`, `dpi_scale`) are synchronized via `Arc<RwLock<_>>`/`Mutex`.
// DX12 DirectComposition swapchain binding to an HWND is thread-safe per Win32/DXGI contract.
unsafe impl Send for OverlayWindow {}
// SAFETY: See `Send` invariant above; all interior state is lock-guarded.
unsafe impl Sync for OverlayWindow {}

impl OverlayWindow {
    /// Creates a borderless transparent topmost overlay window covering `bounds`.
    pub fn create(
        bounds: PixelRect,
        initial_scene: LiquidHitScene,
    ) -> Result<Arc<Self>, Win11Error> {
        let hit_scene = Arc::new(RwLock::new(initial_scene));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let bounds_lock = Arc::new(RwLock::new(bounds));
        let dpi_lock = Arc::new(RwLock::new(1.0_f32));

        #[cfg(windows)]
        {
            create_win32_overlay(bounds, hit_scene, events, bounds_lock, dpi_lock)
        }

        #[cfg(not(windows))]
        {
            Ok(Arc::new(Self {
                hwnd_raw: 0,
                hinstance_raw: 0,
                bounds: bounds_lock,
                dpi_scale: dpi_lock,
                hit_scene,
                events,
                keyboard_interactive: AtomicBool::new(false),
                saved_foreground_hwnd: AtomicUsize::new(0),
            }))
        }
    }

    /// Switches the overlay window between non-activating chrome (`WS_EX_NOACTIVATE`) and
    /// keyboard-interactive focus mode (for Launcher, Notes, Wallhaven Search, and ConPTY Terminal),
    /// automatically saving and restoring the user's previous foreground window (`FocusReturn`).
    pub fn set_keyboard_interactive(&self, interactive: bool) {
        let prev = self
            .keyboard_interactive
            .swap(interactive, Ordering::SeqCst);
        if prev == interactive {
            return;
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::HWND;
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetForegroundWindow, GetWindowLongPtrW, IsWindow, SetForegroundWindow,
                SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
            };

            if self.hwnd_raw == 0 {
                return;
            }
            let hwnd = self.hwnd_raw as HWND;
            // SAFETY: Toggles `WS_EX_NOACTIVATE` on our owned overlay HWND and saves/restores foreground HWND.
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                if interactive {
                    let fg = GetForegroundWindow();
                    if !fg.is_null() && (fg as usize) != self.hwnd_raw {
                        self.saved_foreground_hwnd
                            .store(fg as usize, Ordering::SeqCst);
                    }
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE as isize));
                    let _ = SetForegroundWindow(hwnd);
                    let _ = SetFocus(hwnd);
                } else {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE as isize));
                    let saved = self.saved_foreground_hwnd.swap(0, Ordering::SeqCst);
                    if saved != 0 {
                        let target = saved as HWND;
                        if IsWindow(target) != 0 {
                            let _ = SetForegroundWindow(target);
                        }
                    }
                }
            }
        }
    }

    /// Updates the exact CPU SDF scene evaluated inside `WM_NCHITTEST` for click-through routing.
    pub fn update_hit_scene(&self, scene: LiquidHitScene) {
        if let Ok(mut guard) = self.hit_scene.write() {
            *guard = scene;
        }
    }

    /// Evaluates whether a window-local point hits Halcyon chrome using the current SDF scene.
    #[must_use]
    pub fn test_local_hit(&self, x: f32, y: f32) -> bool {
        self.hit_scene
            .read()
            .map(|scene| hit_test_point(&scene, x, y))
            .unwrap_or(false)
    }

    /// Drains all pending Win32 messages non-blockingly and returns typed `ShellInputEvent`s.
    pub fn pump_events(&self) -> Vec<ShellInputEvent> {
        #[cfg(windows)]
        {
            use std::mem::zeroed;
            use std::ptr::null_mut;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
            };
            // SAFETY: Standard non-blocking Win32 message drain on the window thread.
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

    /// Returns the overlay window's current screen-space bounds.
    #[must_use]
    pub fn bounds(&self) -> PixelRect {
        self.bounds.read().map(|b| *b).unwrap_or_default()
    }

    /// Returns the window's active DPI scale factor (`1.0` = 96 DPI, `1.5` = 144 DPI).
    #[must_use]
    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale.read().map(|d| *d).unwrap_or(1.0)
    }

    /// Returns the raw numeric HWND identifier (for filtering Halcyon out of running-app lists).
    #[must_use]
    pub const fn hwnd_id(&self) -> usize {
        self.hwnd_raw
    }
}

impl HasWindowHandle for OverlayWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let Some(nz_hwnd) = NonZeroIsize::new(self.hwnd_raw as isize) else {
            return Err(HandleError::Unavailable);
        };
        let mut handle = Win32WindowHandle::new(nz_hwnd);
        handle.hinstance = NonZeroIsize::new(self.hinstance_raw as isize);
        // SAFETY: `self.hwnd_raw` and `self.hinstance_raw` stay alive until `OverlayWindow::drop`,
        // and `WindowHandle<'_>` borrows `&self` (or `Arc<OverlayWindow>` keeps it alive for `Surface<'static>`).
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

impl HasDisplayHandle for OverlayWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let handle = WindowsDisplayHandle::new();
        // SAFETY: `WindowsDisplayHandle` carries no pointers and is always valid on Windows.
        Ok(unsafe { DisplayHandle::borrow_raw(RawDisplayHandle::Windows(handle)) })
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::HWND;
            use windows_sys::Win32::System::DataExchange::RemoveClipboardFormatListener;
            use windows_sys::Win32::System::RemoteDesktop::WTSUnRegisterSessionNotification;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DestroyWindow, SetWindowLongPtrW, GWLP_USERDATA,
            };
            if self.hwnd_raw != 0 {
                let hwnd = self.hwnd_raw as HWND;
                // SAFETY: Unregisters clipboard & session listeners and detaches GWLP_USERDATA prior to `DestroyWindow`.
                unsafe {
                    let _ = WTSUnRegisterSessionNotification(hwnd);
                    RemoveClipboardFormatListener(hwnd);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    DestroyWindow(hwnd);
                }
            }
            if self.ctx_ptr != 0 {
                // SAFETY: `ctx_ptr` was allocated via `Box::into_raw` during `create_win32_overlay`
                // and detached from `GWLP_USERDATA` above.
                unsafe {
                    drop(Box::from_raw(self.ctx_ptr as *mut WndProcContext));
                }
            }
        }
    }
}

#[cfg(windows)]
fn create_win32_overlay(
    bounds: PixelRect,
    hit_scene: Arc<RwLock<LiquidHitScene>>,
    events: Arc<Mutex<VecDeque<ShellInputEvent>>>,
    bounds_lock: Arc<RwLock<PixelRect>>,
    dpi_lock: Arc<RwLock<f32>>,
) -> Result<Arc<OverlayWindow>, Win11Error> {
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use std::sync::Once;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, LoadCursorW, RegisterClassExW, SetWindowLongPtrW, SetWindowPos,
        GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_SHOWWINDOW, WNDCLASSEXW,
        WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        WS_VISIBLE,
    };

    static REGISTER_ONCE: Once = Once::new();
    let class_name: Vec<u16> = "HalcyonLiquidOverlayWnd\0".encode_utf16().collect();
    let window_title: Vec<u16> = "Halcyon Desktop Shell\0".encode_utf16().collect();

    // SAFETY: Retrieves current process module handle for Win32 class & window registration.
    let hinstance = unsafe { GetModuleHandleW(null_mut()) };

    REGISTER_ONCE.call_once(|| {
        // SAFETY: Registers process-wide window class once with valid UTF-16 class name and `overlay_wnd_proc`.
        unsafe {
            let mut wc: WNDCLASSEXW = zeroed();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(overlay_wnd_proc);
            wc.hInstance = hinstance;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            let atom = RegisterClassExW(&wc);
            if atom == 0 {
                warn!(
                    "RegisterClassExW returned 0 for HalcyonLiquidOverlayWnd (may already exist)"
                );
            }
        }
    });

    let ex_style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let style = WS_POPUP | WS_VISIBLE;

    // SAFETY: Creates a borderless DirectComposition-ready overlay window spanning `bounds`.
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            window_title.as_ptr(),
            style,
            bounds.left,
            bounds.top,
            bounds.width().max(1),
            bounds.height().max(1),
            null_mut(),
            null_mut(),
            hinstance,
            null_mut(),
        )
    };

    if hwnd.is_null() {
        return Err(Win11Error::Win32 {
            api: "CreateWindowExW(HalcyonLiquidOverlayWnd)",
            code: 1,
        });
    }

    // SAFETY: Queries Per-Monitor-V2 DPI for our newly created window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if dpi > 0 {
        (dpi as f32 / 96.0).clamp(1.0, 4.0)
    } else {
        1.0
    };
    if let Ok(mut d) = dpi_lock.write() {
        *d = scale;
    }

    let ctx = Box::new(WndProcContext {
        hit_scene: Arc::clone(&hit_scene),
        events: Arc::clone(&events),
        bounds: Arc::clone(&bounds_lock),
        dpi_scale: Arc::clone(&dpi_lock),
        touchpad: Mutex::new(TouchpadGestureRecognizer::new()),
    });
    let ctx_ptr = Box::into_raw(ctx) as usize;

    // SAFETY: Stores `WndProcContext` pointer in `GWLP_USERDATA`, registers clipboard, WTS session,
    // and touchpad Raw Input listeners, and promotes window without stealing focus.
    unsafe {
        use windows_sys::Win32::System::DataExchange::AddClipboardFormatListener;
        use windows_sys::Win32::System::RemoteDesktop::{
            WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);
        let _ = AddClipboardFormatListener(hwnd);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let _ = crate::touchpad::register_touchpad_raw_input(hwnd);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            bounds.left,
            bounds.top,
            bounds.width().max(1),
            bounds.height().max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    info!(
        hwnd = hwnd as usize,
        width = bounds.width(),
        height = bounds.height(),
        dpi_scale = scale,
        "created DirectComposition-ready Halcyon overlay window"
    );

    Ok(Arc::new(OverlayWindow {
        hwnd_raw: hwnd as usize,
        hinstance_raw: hinstance as usize,
        bounds: bounds_lock,
        dpi_scale: dpi_lock,
        hit_scene,
        events,
        keyboard_interactive: AtomicBool::new(false),
        saved_foreground_hwnd: AtomicUsize::new(0),
        ctx_ptr,
    }))
}

#[cfg(windows)]
unsafe extern "system" fn overlay_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetWindowLongPtrW, GWLP_USERDATA, HTCLIENT, HTTRANSPARENT, WM_CHAR,
        WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
        WM_NCHITTEST, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };
    const WM_INPUT_MSG: u32 = 0x00FF;
    const WM_POWERBROADCAST_MSG: u32 = 0x0218;
    const WM_WTSSESSION_CHANGE_MSG: u32 = 0x02B1;
    const WM_CLIPBOARDUPDATE_MSG: u32 = 0x031D;
    const WTS_SESSION_LOCK_EVENT: usize = 0x7;
    const WTS_SESSION_UNLOCK_EVENT: usize = 0x8;
    const PBT_APMRESUMESUSPEND_EVENT: usize = 0x7;
    const PBT_APMRESUMEAUTOMATIC_EVENT: usize = 0x12;

    let raw_ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw_ctx == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &*(raw_ctx as *const WndProcContext);

    let unpack_xy = |lp: isize| -> (f32, f32) {
        let x = ((lp & 0xFFFF) as u16 as i16) as f32;
        let y = (((lp >> 16) & 0xFFFF) as u16 as i16) as f32;
        (x, y)
    };

    let read_mods = |wp: usize| -> ModifiersState {
        ModifiersState {
            ctrl: (wp & 0x0008) != 0,
            shift: (wp & 0x0004) != 0,
            alt: (GetKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0,
            win: ((GetKeyState(i32::from(VK_LWIN)) | GetKeyState(i32::from(VK_RWIN))) as u16
                & 0x8000)
                != 0,
        }
    };

    match msg {
        WM_NCHITTEST => {
            let sx = ((lparam & 0xFFFF) as u16 as i16) as i32;
            let sy = (((lparam >> 16) & 0xFFFF) as u16 as i16) as i32;
            let mut pt = POINT { x: sx, y: sy };
            ScreenToClient(hwnd, &mut pt);
            let is_hit = ctx
                .hit_scene
                .read()
                .map(|scene| hit_test_point(&scene, pt.x as f32, pt.y as f32))
                .unwrap_or(false);
            if is_hit {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_xy(lparam);
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::PointerMove { x, y });
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN
        | WM_MBUTTONUP => {
            let (x, y) = unpack_xy(lparam);
            let (button, pressed) = match msg {
                WM_LBUTTONDOWN => (PointerButton::Left, true),
                WM_LBUTTONUP => (PointerButton::Left, false),
                WM_RBUTTONDOWN => (PointerButton::Right, true),
                WM_RBUTTONUP => (PointerButton::Right, false),
                WM_MBUTTONDOWN => (PointerButton::Middle, true),
                _ => (PointerButton::Middle, false),
            };
            let modifiers = read_mods(wparam);
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::PointerButton {
                    x,
                    y,
                    button,
                    pressed,
                    modifiers,
                });
            }
            0
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let sx = ((lparam & 0xFFFF) as u16 as i16) as i32;
            let sy = (((lparam >> 16) & 0xFFFF) as u16 as i16) as i32;
            let mut pt = POINT { x: sx, y: sy };
            ScreenToClient(hwnd, &mut pt);
            let ticks = (((wparam >> 16) & 0xFFFF) as u16 as i16) as f32 / 120.0;
            let (delta_x, delta_y) = if msg == WM_MOUSEHWHEEL {
                (ticks, 0.0)
            } else {
                (0.0, ticks)
            };
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::MouseWheel {
                    x: pt.x as f32,
                    y: pt.y as f32,
                    delta_x,
                    delta_y,
                });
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
            let suggested = lparam as *const RECT;
            let new_bounds = if !suggested.is_null() {
                let r = *suggested;
                PixelRect::new(r.left, r.top, r.right, r.bottom)
            } else {
                ctx.bounds.read().map(|b| *b).unwrap_or_default()
            };
            if let Ok(mut d) = ctx.dpi_scale.write() {
                *d = scale;
            }
            if let Ok(mut b) = ctx.bounds.write() {
                *b = new_bounds;
            }
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::DpiScaleChanged { scale, new_bounds });
            }
            0
        }
        WM_DISPLAYCHANGE => {
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::DisplayTopologyChanged);
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let vk = (wparam & 0xFFFF) as u16;
            let scan_code = ((lparam >> 16) & 0xFF) as u16;
            let modifiers = ModifiersState {
                ctrl: (GetKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0,
                shift: (GetKeyState(i32::from(VK_SHIFT)) as u16 & 0x8000) != 0,
                alt: (GetKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0,
                win: ((GetKeyState(i32::from(VK_LWIN)) | GetKeyState(i32::from(VK_RWIN))) as u16
                    & 0x8000)
                    != 0,
            };
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::KeyInput {
                    vk,
                    scan_code,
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
                        q.push_back(ShellInputEvent::TextChar(ch));
                    }
                }
            }
            0
        }
        WM_CLIPBOARDUPDATE_MSG => {
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::ClipboardUpdated);
            }
            0
        }
        WM_WTSSESSION_CHANGE_MSG => {
            if wparam == WTS_SESSION_LOCK_EVENT || wparam == WTS_SESSION_UNLOCK_EVENT {
                if let Ok(mut q) = ctx.events.lock() {
                    q.push_back(ShellInputEvent::SessionLockChanged {
                        locked: wparam == WTS_SESSION_LOCK_EVENT,
                    });
                }
            }
            0
        }
        WM_POWERBROADCAST_MSG => {
            if wparam == PBT_APMRESUMESUSPEND_EVENT || wparam == PBT_APMRESUMEAUTOMATIC_EVENT {
                if let Ok(mut q) = ctx.events.lock() {
                    q.push_back(ShellInputEvent::SystemResumedFromSleep);
                }
            }
            1
        }
        WM_INPUT_MSG => {
            if let Ok(mut rec) = ctx.touchpad.lock() {
                if let Some(gesture) = crate::touchpad::process_wm_input(lparam, &mut rec) {
                    if let Ok(mut q) = ctx.events.lock() {
                        q.push_back(ShellInputEvent::Touchpad(gesture));
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            if let Ok(mut q) = ctx.events.lock() {
                q.push_back(ShellInputEvent::CloseRequested);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
