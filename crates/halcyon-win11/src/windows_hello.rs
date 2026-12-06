//! Native Windows Hello biometric/PIN verification (`UserConsentVerifier`),
//! Win32 user idle detection (`GetLastInputInfo`), system uptime, and session power controls.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use serde::{Deserialize, Serialize};
use tracing::info;

/// Availability status reported by Windows Hello (`UserConsentVerifier::CheckAvailabilityAsync`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HelloAvailability {
    Available,
    DeviceNotPresent,
    NotConfiguredForUser,
    DisabledByPolicy,
    DeviceBusy,
    Unsupported,
}

impl HelloAvailability {
    /// Human-readable status string shown on the Lock Screen & Halcyon Studio diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Available => "Windows Hello Ready (PIN / Biometrics)",
            Self::DeviceNotPresent => "Windows Hello Hardware Not Present",
            Self::NotConfiguredForUser => "Windows Hello Not Configured",
            Self::DisabledByPolicy => "Windows Hello Disabled by Policy",
            Self::DeviceBusy => "Windows Hello Device Busy",
            Self::Unsupported => "Windows Hello Unavailable",
        }
    }
}

/// Outcome of an asynchronous `UserConsentVerifier::RequestVerificationAsync` challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HelloVerifyOutcome {
    Verified,
    Canceled,
    NotConfigured,
    RetriesExhausted,
    Failed(String),
}

/// Session power action executable from Bar Power Menu or the 3-Column Lock Screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionPowerOp {
    Sleep,
    Restart,
    Shutdown,
    LockNativeWorkstation,
}

/// Non-blocking Windows Hello challenge coordinator keeping the 120fps DX12 Lock Screen responsive.
pub struct WindowsHelloVerifier {
    verifying: Arc<AtomicBool>,
    outcome: Arc<Mutex<Option<HelloVerifyOutcome>>>,
}

impl Default for WindowsHelloVerifier {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsHelloVerifier {
    /// Creates an idle Windows Hello verifier bridge.
    #[must_use]
    pub fn new() -> Self {
        Self {
            verifying: Arc::new(AtomicBool::new(false)),
            outcome: Arc::new(Mutex::new(None)),
        }
    }

    /// Queries native Windows Hello availability for the active Windows user account.
    #[must_use]
    pub fn query_availability() -> HelloAvailability {
        #[cfg(windows)]
        {
            use windows::Security::Credentials::UI::{
                UserConsentVerifier, UserConsentVerifierAvailability,
            };
            use windows::Win32::System::Com::{
                CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED,
            };

            // SAFETY: Initializes COM MTA for this query and uninitializes before returning.
            let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let status = UserConsentVerifier::CheckAvailabilityAsync()
                .and_then(|op| op.get())
                .map(|avail| match avail {
                    UserConsentVerifierAvailability::Available => HelloAvailability::Available,
                    UserConsentVerifierAvailability::DeviceNotPresent => {
                        HelloAvailability::DeviceNotPresent
                    }
                    UserConsentVerifierAvailability::NotConfiguredForUser => {
                        HelloAvailability::NotConfiguredForUser
                    }
                    UserConsentVerifierAvailability::DisabledByPolicy => {
                        HelloAvailability::DisabledByPolicy
                    }
                    UserConsentVerifierAvailability::DeviceBusy => HelloAvailability::DeviceBusy,
                    _ => HelloAvailability::Unsupported,
                })
                .unwrap_or(HelloAvailability::Unsupported);

            if com_ok {
                // SAFETY: Matches `CoInitializeEx` above on this thread.
                unsafe {
                    CoUninitialize();
                }
            }
            status
        }

        #[cfg(not(windows))]
        {
            HelloAvailability::Unsupported
        }
    }

    /// Returns `true` while a Windows Hello biometric/PIN prompt is currently open.
    #[must_use]
    pub fn is_verifying(&self) -> bool {
        self.verifying.load(Ordering::SeqCst)
    }

    /// Starts an asynchronous Windows Hello challenge on a worker thread.
    /// Returns `false` if a challenge is already in flight.
    pub fn request_verification(&self, prompt: &str) -> bool {
        if self
            .verifying
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        if let Ok(mut slot) = self.outcome.lock() {
            *slot = None;
        }
        let verifying = Arc::clone(&self.verifying);
        let outcome_slot = Arc::clone(&self.outcome);
        let message = prompt.to_string();

        thread::spawn(move || {
            let outcome = run_windows_hello_sync(&message);
            if let Ok(mut slot) = outcome_slot.lock() {
                *slot = Some(outcome);
            }
            verifying.store(false, Ordering::SeqCst);
        });
        true
    }

    /// Consumes the completed Windows Hello verification result if available.
    pub fn poll_outcome(&self) -> Option<HelloVerifyOutcome> {
        self.outcome.lock().ok().and_then(|mut slot| slot.take())
    }
}

fn run_windows_hello_sync(prompt: &str) -> HelloVerifyOutcome {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Security::Credentials::UI::{
            UserConsentVerificationResult, UserConsentVerifier,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        // SAFETY: Initializes COM MTA on the dedicated verification worker thread.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };

        let result = match UserConsentVerifier::RequestVerificationAsync(&HSTRING::from(prompt))
            .and_then(|op| op.get())
        {
            Ok(UserConsentVerificationResult::Verified) => HelloVerifyOutcome::Verified,
            Ok(UserConsentVerificationResult::Canceled) => HelloVerifyOutcome::Canceled,
            Ok(UserConsentVerificationResult::DeviceNotPresent)
            | Ok(UserConsentVerificationResult::NotConfiguredForUser) => {
                HelloVerifyOutcome::NotConfigured
            }
            Ok(UserConsentVerificationResult::RetriesExhausted) => {
                HelloVerifyOutcome::RetriesExhausted
            }
            Ok(other) => HelloVerifyOutcome::Failed(format!("Windows Hello status: {other:?}")),
            Err(err) => HelloVerifyOutcome::Failed(err.to_string()),
        };

        if com_ok {
            // SAFETY: Matches `CoInitializeEx` on this worker thread.
            unsafe {
                CoUninitialize();
            }
        }
        result
    }

    #[cfg(not(windows))]
    {
        let _ = prompt;
        HelloVerifyOutcome::Verified
    }
}

/// Returns seconds elapsed since the last mouse or keyboard input on Windows (`GetLastInputInfo`).
#[must_use]
pub fn query_user_idle_seconds() -> u32 {
    #[cfg(windows)]
    {
        use std::mem::size_of;
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info.cbSize` is initialized to exact `LASTINPUTINFO` struct size.
        let ok = unsafe { GetLastInputInfo(&mut info) };
        if ok == 0 {
            return 0;
        }
        // SAFETY: `GetTickCount` is a thread-safe kernel uptime counter query.
        let now_ms = unsafe { GetTickCount() };
        now_ms.wrapping_sub(info.dwTime) / 1000
    }

    #[cfg(not(windows))]
    {
        0
    }
}

/// Formats system uptime (`GetTickCount64`) compactly as `"Xd Xh Xm"` or `"Xh Xm"`.
#[must_use]
pub fn query_system_uptime_compact() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::GetTickCount64;
        // SAFETY: `GetTickCount64` returns monotonic milliseconds since system boot.
        let ms = unsafe { GetTickCount64() };
        format_uptime_secs(ms / 1000)
    }

    #[cfg(not(windows))]
    {
        format_uptime_secs(0)
    }
}

/// Pure-Rust formatter for monotonic uptime seconds.
#[must_use]
pub fn format_uptime_secs(total_secs: u64) -> String {
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

/// Executes a Windows 11 session power operation cleanly.
pub fn execute_session_power_op(op: SessionPowerOp) -> bool {
    info!(?op, "executing Windows session power operation");

    #[cfg(windows)]
    {
        use std::process::Command;
        use windows_sys::Win32::System::Power::SetSuspendState;
        use windows_sys::Win32::System::Shutdown::LockWorkStation;

        match op {
            SessionPowerOp::LockNativeWorkstation => {
                // SAFETY: Standard Win32 `LockWorkStation` request for the active user session.
                unsafe { LockWorkStation() != 0 }
            }
            SessionPowerOp::Sleep => {
                // SAFETY: Requests standard S3/Modern Standby sleep without forcing data loss.
                unsafe { SetSuspendState(0, 0, 0) != 0 }
            }
            SessionPowerOp::Restart => Command::new("shutdown.exe")
                .args(["/r", "/t", "0"])
                .spawn()
                .is_ok(),
            SessionPowerOp::Shutdown => Command::new("shutdown.exe")
                .args(["/s", "/t", "0"])
                .spawn()
                .is_ok(),
        }
    }

    #[cfg(not(windows))]
    {
        let _ = op;
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn formats_uptime_durations_compactly() {
        assert_eq!(format_uptime_secs(45), "0m");
        assert_eq!(format_uptime_secs(3_600 * 3 + 60 * 14), "3h 14m");
        assert_eq!(format_uptime_secs(86_400 * 2 + 3_600 * 5 + 120), "2d 5h 2m");
    }

    #[test]
    fn hello_availability_labels_are_non_empty() {
        assert!(!HelloAvailability::Available.label().is_empty());
        assert!(!HelloAvailability::NotConfiguredForUser.label().is_empty());
    }
}
