//! Isolated `Ctrl + Shift + Alt + R` Panic Restore watchdog thread.
//!
//! Runs on its own OS message pump independent of the GPU compositor thread so that
//! even during a shader stall or lockup, pressing `Ctrl+Shift+Alt+R` restores stock
//! Windows 11 in under 200ms.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use tracing::{error, info, warn};

use crate::restore_journal::RestoreJournal;
use crate::shell_cloak::emergency_restore_windows_shell;

/// Win32 hotkey identifier for Halcyon's Panic Escape Hatch.
pub const PANIC_HOTKEY_ID: i32 = 0x4841;

/// Live handle to the isolated Panic Restore watchdog thread.
pub struct PanicWatchdog {
    triggered: Arc<AtomicBool>,
    #[cfg(windows)]
    thread_id: Arc<AtomicU32>,
    #[cfg(not(windows))]
    _thread_id: Arc<AtomicU32>,
    handle: Option<JoinHandle<()>>,
}

impl PanicWatchdog {
    /// Spawns the isolated watchdog thread listening for `Ctrl + Shift + Alt + R`.
    /// When pressed, immediately invokes `emergency_restore_windows_shell` and `on_panic`.
    pub fn spawn<F>(journal: RestoreJournal, on_panic: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        let triggered = Arc::new(AtomicBool::new(false));
        let thread_id = Arc::new(AtomicU32::new(0));

        let triggered_bg = Arc::clone(&triggered);
        let tid_bg = Arc::clone(&thread_id);

        let handle = thread::Builder::new()
            .name("halcyon-panic-watchdog".to_string())
            .spawn(move || {
                run_watchdog_loop(journal, triggered_bg, tid_bg, on_panic);
            })
            .ok();

        Self {
            triggered,
            #[cfg(windows)]
            thread_id,
            #[cfg(not(windows))]
            _thread_id: thread_id,
            handle,
        }
    }

    /// Returns `true` if the user triggered `Ctrl + Shift + Alt + R`.
    #[must_use]
    pub fn was_triggered(&self) -> bool {
        self.triggered.load(Ordering::SeqCst)
    }

    /// Programmatically triggers emergency restore cleanly (used by Halcyon Studio button & tests).
    pub fn trigger_now(&self, journal: &RestoreJournal) {
        self.triggered.store(true, Ordering::SeqCst);
        if let Err(err) = emergency_restore_windows_shell(journal) {
            error!(error = %err, "emergency restore returned error");
        }
    }
}

impl Drop for PanicWatchdog {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            let tid = self.thread_id.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: Posts standard WM_QUIT to our own registered watchdog thread ID.
                unsafe {
                    PostThreadMessageW(tid, WM_QUIT, 0, 0);
                }
            }
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(windows)]
fn run_watchdog_loop<F>(
    journal: RestoreJournal,
    triggered: Arc<AtomicBool>,
    tid_out: Arc<AtomicU32>,
    on_panic: F,
) where
    F: Fn() + Send + 'static,
{
    use std::mem::zeroed;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    // SAFETY: Registers thread-local global hotkey Ctrl+Shift+Alt+R and runs standard Win32 message loop.
    unsafe {
        let tid = GetCurrentThreadId();
        tid_out.store(tid, Ordering::SeqCst);

        let modifiers = MOD_CONTROL | MOD_SHIFT | MOD_ALT | MOD_NOREPEAT;
        let ok = RegisterHotKey(null_mut(), PANIC_HOTKEY_ID, modifiers, u32::from(b'R'));
        if ok == 0 {
            warn!("failed to register Ctrl+Shift+Alt+R Panic Restore hotkey (already claimed?)");
            return;
        }
        info!("Panic Restore watchdog armed (Ctrl+Shift+Alt+R)");

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY && msg.wParam as i32 == PANIC_HOTKEY_ID {
                warn!("PANIC RESTORE TRIGGERED (Ctrl+Shift+Alt+R) — restoring Windows 11 now");
                triggered.store(true, Ordering::SeqCst);
                if let Err(err) = emergency_restore_windows_shell(&journal) {
                    error!(error = %err, "panic restore reported error");
                }
                on_panic();
                break;
            }
        }

        UnregisterHotKey(null_mut(), PANIC_HOTKEY_ID);
    }
}

#[cfg(not(windows))]
fn run_watchdog_loop<F>(
    _journal: RestoreJournal,
    _triggered: Arc<AtomicBool>,
    _tid_out: Arc<AtomicU32>,
    _on_panic: F,
) where
    F: Fn() + Send + 'static,
{
}
