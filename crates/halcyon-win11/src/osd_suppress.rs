//! Safe Windows 11 native Volume/Brightness OSD suppression and display brightness controller.
//!
//! Carefully cloaks ONLY small stock hardware OSD flyout windows (`NativeHWNDHost` <= 420×220
//! or bottom-centered OSD `XamlExplorerHostIslandWindow` <= 360×120), never touching Alt+Tab
//! or Snap Assist islands, and cleanly restores every cloaked HWND on drop or Panic Restore.

use std::collections::BTreeSet;

/// Tracks and reversibly suppresses Windows 11's native volume/brightness OSD flyouts.
#[derive(Debug, Default)]
pub struct NativeOsdSuppressor {
    cloaked_hwnds: BTreeSet<usize>,
    hidden_legacy_hwnds: BTreeSet<usize>,
}

impl NativeOsdSuppressor {
    /// Creates a new native OSD suppressor.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scans for and reversibly hides any active stock Windows 11 hardware volume/brightness OSD.
    pub fn suppress_once(&mut self) -> usize {
        #[cfg(windows)]
        {
            suppress_windows_native_osd(&mut self.cloaked_hwnds, &mut self.hidden_legacy_hwnds)
        }
        #[cfg(not(windows))]
        {
            0
        }
    }

    /// Restores every previously cloaked or hidden native Windows OSD window immediately.
    pub fn restore_all(&mut self) {
        #[cfg(windows)]
        {
            restore_windows_native_osd(&mut self.cloaked_hwnds, &mut self.hidden_legacy_hwnds);
        }
        self.cloaked_hwnds.clear();
        self.hidden_legacy_hwnds.clear();
    }

    /// Returns the number of currently suppressed native OSD window handles.
    #[must_use]
    pub fn suppressed_count(&self) -> usize {
        self.cloaked_hwnds.len() + self.hidden_legacy_hwnds.len()
    }
}

impl Drop for NativeOsdSuppressor {
    fn drop(&mut self) {
        self.restore_all();
    }
}

/// Classifies whether a `XamlExplorerHostIslandWindow` rectangle matches Windows 11's compact
/// bottom-centered hardware Volume/Brightness OSD (and NOT larger Alt+Tab / Snap Assist islands).
#[must_use]
pub const fn is_compact_win11_osd_rect(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    screen_w: i32,
    screen_h: i32,
) -> bool {
    let w = right - left;
    let h = bottom - top;
    if w <= 0 || h <= 0 || w > 360 || h > 120 {
        return false;
    }
    let center_x = left + w / 2;
    let near_center_x = (center_x - screen_w / 2).abs() <= 160;
    let near_bottom = top >= screen_h - 240;
    near_center_x && near_bottom
}

#[cfg(windows)]
fn suppress_windows_native_osd(
    cloaked: &mut BTreeSet<usize>,
    hidden_legacy: &mut BTreeSet<usize>,
) -> usize {
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GetClassNameW, GetSystemMetrics, GetWindowRect,
        IsWindowVisible, ShowWindow, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE,
    };

    struct ScanState<'a> {
        screen_w: i32,
        screen_h: i32,
        cloaked: &'a mut BTreeSet<usize>,
        hidden_legacy: &'a mut BTreeSet<usize>,
        newly_suppressed: usize,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam as *mut ScanState<'_>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut class_buf = [0u16; 128];
        let len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);

        let mut rect: RECT = zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return 1;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;

        if class_name == "NativeHWNDHost" && w > 0 && h > 0 && w <= 420 && h <= 220 {
            let child_cls: Vec<u16> = "DirectUIHWND\0".encode_utf16().collect();
            if !FindWindowExW(hwnd, null_mut(), child_cls.as_ptr(), null_mut()).is_null() {
                ShowWindow(hwnd, SW_HIDE);
                if state.hidden_legacy.insert(hwnd as usize) {
                    state.newly_suppressed += 1;
                }
            }
        } else if class_name == "XamlExplorerHostIslandWindow"
            && is_compact_win11_osd_rect(
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                state.screen_w,
                state.screen_h,
            )
        {
            let cloak_on: u32 = 1;
            let hr = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK as u32,
                (&cloak_on as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            if hr == 0 && state.cloaked.insert(hwnd as usize) {
                state.newly_suppressed += 1;
            }
        }
        1
    }

    // SAFETY: Queries primary display metrics and enumerates top-level windows with valid stack state.
    unsafe {
        let mut state = ScanState {
            screen_w: GetSystemMetrics(SM_CXSCREEN).max(1),
            screen_h: GetSystemMetrics(SM_CYSCREEN).max(1),
            cloaked,
            hidden_legacy,
            newly_suppressed: 0,
        };
        EnumWindows(Some(enum_proc), (&mut state as *mut ScanState<'_>) as isize);
        state.newly_suppressed
    }
}

#[cfg(windows)]
fn restore_windows_native_osd(
    cloaked: &mut BTreeSet<usize>,
    hidden_legacy: &mut BTreeSet<usize>,
) {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, ShowWindow, SW_SHOWNA};

    let cloak_off: u32 = 0;
    for &raw in cloaked.iter() {
        let hwnd = raw as HWND;
        // SAFETY: Validates handle before clearing `DWMWA_CLOAK`.
        unsafe {
            if IsWindow(hwnd) != 0 {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAK as u32,
                    (&cloak_off as *const u32).cast(),
                    size_of::<u32>() as u32,
                );
            }
        }
    }
    for &raw in hidden_legacy.iter() {
        let hwnd = raw as HWND;
        // SAFETY: Validates handle before restoring legacy OSD window visibility.
        unsafe {
            if IsWindow(hwnd) != 0 {
                ShowWindow(hwnd, SW_SHOWNA);
            }
        }
    }
}

/// Safe primary display brightness controller backed by DDC/CI (`Dxva2`) with software fallback.
#[derive(Debug, Clone)]
pub struct DisplayBrightnessController {
    cached_level: f32,
}

impl Default for DisplayBrightnessController {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayBrightnessController {
    /// Initializes the display brightness controller and queries current brightness if available.
    #[must_use]
    pub fn new() -> Self {
        let mut ctrl = Self { cached_level: 0.75 };
        let _ = ctrl.refresh();
        ctrl
    }

    /// Returns the last known brightness in `[0.0, 1.0]`.
    #[must_use]
    pub const fn level(&self) -> f32 {
        self.cached_level
    }

    /// Queries the primary monitor's hardware brightness via `Dxva2` if supported.
    pub fn refresh(&mut self) -> f32 {
        #[cfg(windows)]
        if let Some(level) = query_primary_monitor_brightness() {
            self.cached_level = level;
        }
        self.cached_level
    }

    /// Sets brightness in `[0.0, 1.0]` via `Dxva2` when supported and updates the cached scalar.
    pub fn set_level(&mut self, level: f32) -> f32 {
        let clamped = level.clamp(0.05, 1.0);
        self.cached_level = clamped;
        #[cfg(windows)]
        {
            let _ = apply_primary_monitor_brightness(clamped);
        }
        self.cached_level
    }

    /// Adjusts brightness by `delta` (e.g., `+0.05` or `-0.05`).
    pub fn step(&mut self, delta: f32) -> f32 {
        self.set_level(self.cached_level + delta)
    }
}

#[cfg(windows)]
fn query_primary_monitor_brightness() -> Option<f32> {
    use std::mem::zeroed;
    use windows_sys::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR,
    };
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};

    // SAFETY: Queries primary HMONITOR and safely destroys any allocated `PHYSICAL_MONITOR` handles.
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hmon.is_null() {
            return None;
        }
        let mut count: u32 = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) == 0 || count == 0 {
            return None;
        }
        let mut monitors: Vec<PHYSICAL_MONITOR> = vec![zeroed(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, count, monitors.as_mut_ptr()) == 0 {
            return None;
        }
        let mut min_b = 0u32;
        let mut cur_b = 0u32;
        let mut max_b = 0u32;
        let ok = GetMonitorBrightness(
            monitors[0].hPhysicalMonitor,
            &mut min_b,
            &mut cur_b,
            &mut max_b,
        );
        DestroyPhysicalMonitors(count, monitors.as_mut_ptr());
        if ok != 0 && max_b > min_b {
            Some(((cur_b.saturating_sub(min_b)) as f32 / (max_b - min_b) as f32).clamp(0.0, 1.0))
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn apply_primary_monitor_brightness(level: f32) -> bool {
    use std::mem::zeroed;
    use windows_sys::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    };
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};

    // SAFETY: Queries primary monitor range via `Dxva2`, writes clamped brightness, and destroys handles.
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hmon.is_null() {
            return false;
        }
        let mut count: u32 = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) == 0 || count == 0 {
            return false;
        }
        let mut monitors: Vec<PHYSICAL_MONITOR> = vec![zeroed(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, count, monitors.as_mut_ptr()) == 0 {
            return false;
        }
        let mut min_b = 0u32;
        let mut cur_b = 0u32;
        let mut max_b = 100u32;
        let _ = GetMonitorBrightness(
            monitors[0].hPhysicalMonitor,
            &mut min_b,
            &mut cur_b,
            &mut max_b,
        );
        let span = max_b.saturating_sub(min_b).max(1);
        let target = min_b + (span as f32 * level.clamp(0.0, 1.0)).round() as u32;
        let ok = SetMonitorBrightness(monitors[0].hPhysicalMonitor, target) != 0;
        DestroyPhysicalMonitors(count, monitors.as_mut_ptr());
        ok
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn win11_osd_rect_filter_targets_only_compact_bottom_flyouts() {
        // Typical 220x64 centered bottom volume OSD on 1920x1080
        assert!(is_compact_win11_osd_rect(850, 960, 1070, 1024, 1920, 1080));
        // Large Alt+Tab / Snap Assist island MUST NOT be cloaked
        assert!(!is_compact_win11_osd_rect(200, 150, 1720, 930, 1920, 1080));
        // Small top-left corner tooltip MUST NOT be cloaked
        assert!(!is_compact_win11_osd_rect(20, 20, 220, 80, 1920, 1080));
    }
}
