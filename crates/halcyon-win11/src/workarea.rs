//! Multi-monitor geometry enumeration and screen workarea inset reservation (`SHAppBarMessage`).

use serde::{Deserialize, Serialize};

use halcyon_config::{BarConfig, FrameConfig, ScreenEdge};

/// Axis-aligned integer pixel rectangle in virtual desktop screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PixelRect {
    /// Constructs a rectangle from `(left, top, right, bottom)`.
    #[must_use]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Rectangle width in physical pixels.
    #[must_use]
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    /// Rectangle height in physical pixels.
    #[must_use]
    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    /// Applies per-edge margins `(left, top, right, bottom)` safely without inverting bounds.
    #[must_use]
    pub fn inset(self, left: i32, top: i32, right: i32, bottom: i32) -> Self {
        let new_left = self.left.saturating_add(left.max(0));
        let new_top = self.top.saturating_add(top.max(0));
        let new_right = self.right.saturating_sub(right.max(0)).max(new_left + 1);
        let new_bottom = self.bottom.saturating_sub(bottom.max(0)).max(new_top + 1);
        Self {
            left: new_left,
            top: new_top,
            right: new_right,
            bottom: new_bottom,
        }
    }
}

/// Snapshot of a physical Windows monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub device_name: String,
    pub bounds: PixelRect,
    pub work_area: PixelRect,
    pub is_primary: bool,
}

/// Computes the exact client workarea inside Halcyon's outer liquid frame and 4-edge Bar
/// so maximized Windows 11 apps sit flush inside the curved viewport without overlapping chrome.
#[must_use]
pub fn compute_halcyon_workarea(
    monitor: &MonitorInfo,
    frame: &FrameConfig,
    bar: &BarConfig,
    dpi_scale: f32,
) -> PixelRect {
    let scale = dpi_scale.clamp(1.0, 4.0);
    let base_inset = if frame.enabled && frame.reserve_workarea {
        (frame.thickness_px * scale).round() as i32
    } else {
        0
    };

    let mut left = base_inset;
    let mut top = base_inset;
    let mut right = base_inset;
    let mut bottom = base_inset;

    let bar_active = bar.enabled && (monitor.is_primary || bar.show_on_all_monitors);
    if bar_active {
        let bar_px = (bar.thickness_px * scale).round() as i32;
        match bar.edge {
            ScreenEdge::Left => left = left.max(bar_px),
            ScreenEdge::Right => right = right.max(bar_px),
            ScreenEdge::Top => top = top.max(bar_px),
            ScreenEdge::Bottom => bottom = bottom.max(bar_px),
        }
    }

    monitor.bounds.inset(left, top, right, bottom)
}

/// Enumerates all active physical monitors on Windows 11.
#[must_use]
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use std::ptr::null_mut;
        use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT, TRUE};
        use windows_sys::Win32::Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
        };

        unsafe extern "system" fn enum_proc(
            hmon: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            data: LPARAM,
        ) -> BOOL {
            let list = &mut *(data as *mut Vec<MonitorInfo>);
            let mut info: MONITORINFOEXW = zeroed();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hmon, (&mut info.monitorInfo as *mut _).cast()) != 0 {
                let end = info
                    .szDevice
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szDevice.len());
                let name = String::from_utf16_lossy(&info.szDevice[..end]);
                let m = info.monitorInfo.rcMonitor;
                let w = info.monitorInfo.rcWork;
                list.push(MonitorInfo {
                    device_name: name,
                    bounds: PixelRect::new(m.left, m.top, m.right, m.bottom),
                    work_area: PixelRect::new(w.left, w.top, w.right, w.bottom),
                    is_primary: (info.monitorInfo.dwFlags & 1) != 0,
                });
            }
            TRUE
        }

        let mut monitors: Vec<MonitorInfo> = Vec::new();
        // SAFETY: `monitors` outlives the synchronous `EnumDisplayMonitors` callback invocation.
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null_mut(),
                Some(enum_proc),
                (&mut monitors as *mut Vec<MonitorInfo>) as LPARAM,
            );
        }
        monitors
    }

    #[cfg(not(windows))]
    {
        vec![MonitorInfo {
            device_name: "VIRTUAL-1".to_string(),
            bounds: PixelRect::new(0, 0, 1920, 1080),
            work_area: PixelRect::new(0, 0, 1920, 1080),
            is_primary: true,
        }]
    }
}

/// Applies a reserved workarea rectangle to the primary desktop via `SystemParametersInfoW`.
pub fn apply_primary_workarea(rect: PixelRect) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETWORKAREA,
        };
        let mut r = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        // SAFETY: Passes a valid mutable `RECT` pointer to `SPI_SETWORKAREA`.
        unsafe {
            SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                (&mut r as *mut RECT).cast(),
                SPIF_SENDCHANGE,
            ) != 0
        }
    }

    #[cfg(not(windows))]
    {
        let _ = rect;
        true
    }
}
