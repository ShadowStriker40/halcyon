//! Live Windows AC/DC power state and fullscreen game/application detector feeding `halcyon-gpu`.

use halcyon_gpu::{PowerSource, WorkloadState};

use crate::workarea::PixelRect;

/// Polls Windows `GetSystemPowerStatus` to determine AC vs. DC Battery & Windows Battery Saver.
#[must_use]
pub fn query_power_source() -> PowerSource {
    #[cfg(windows)]
    {
        use std::mem::zeroed;
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

        // SAFETY: Zero-initialized `SYSTEM_POWER_STATUS` populated by Win32 `GetSystemPowerStatus`.
        let mut status: SYSTEM_POWER_STATUS = unsafe { zeroed() };
        let ok = unsafe { GetSystemPowerStatus(&mut status) };
        if ok != 0 && status.ACLineStatus == 0 {
            let percent = if status.BatteryLifePercent <= 100 {
                status.BatteryLifePercent
            } else {
                100
            };
            return PowerSource::DcBattery {
                percent,
                windows_battery_saver: status.SystemStatusFlag != 0,
            };
        }
        PowerSource::Ac
    }

    #[cfg(not(windows))]
    {
        PowerSource::Ac
    }
}

/// Inspects the foreground window bounds against physical monitor bounds to classify
/// `WorkloadState::Desktop` vs `WorkloadState::FullscreenApp` / `FullscreenGame`.
#[must_use]
pub fn detect_foreground_workload() -> WorkloadState {
    #[cfg(windows)]
    {
        use std::mem::zeroed;
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};

        // SAFETY: Standard Win32 foreground window geometry query.
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_null() {
            return WorkloadState::Desktop;
        }
        let mut r: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(fg, &mut r) } == 0 {
            return WorkloadState::Desktop;
        }

        let win_rect = PixelRect::new(r.left, r.top, r.right, r.bottom);
        let monitors = crate::workarea::enumerate_monitors();
        classify_rect_against_monitors(win_rect, &monitors)
    }

    #[cfg(not(windows))]
    {
        WorkloadState::Desktop
    }
}

/// Pure geometric helper classifying whether `win_rect` covers any monitor edge-to-edge.
#[must_use]
pub fn classify_rect_against_monitors(
    win_rect: PixelRect,
    monitors: &[crate::workarea::MonitorInfo],
) -> WorkloadState {
    for m in monitors {
        let covers = win_rect.left <= m.bounds.left
            && win_rect.top <= m.bounds.top
            && win_rect.right >= m.bounds.right
            && win_rect.bottom >= m.bounds.bottom;
        if covers && win_rect.width() >= 640 && win_rect.height() >= 480 {
            return WorkloadState::FullscreenApp;
        }
    }
    WorkloadState::Desktop
}
