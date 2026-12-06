//! Dual-Engine Windows 11 shell controller: Deep Cloak Mode + optional Pure Shell Mode.

use std::path::Path;

use tracing::{info, warn};

use halcyon_config::ShellTakeoverMode;

use crate::error::Win11Error;
use crate::restore_journal::{RestoreJournal, RestoreJournalState};

/// Summary of actions applied when engaging or restoring Windows 11 shell takeover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellTakeoverReport {
    pub mode: ShellTakeoverMode,
    pub primary_taskbar_cloaked: bool,
    pub secondary_taskbars_cloaked: usize,
    pub winlogon_shell_updated: bool,
}

/// Validates that a Pure Shell executable path exists on disk before modifying `Winlogon\Shell`.
pub fn validate_pure_shell_binary(exe_path: &Path) -> Result<(), Win11Error> {
    if !exe_path.is_file() {
        return Err(Win11Error::MissingShellExecutable(exe_path.to_path_buf()));
    }
    Ok(())
}

/// Engages Halcyon takeover cleanly after journaling pre-existing Windows state.
pub fn engage_takeover(
    mode: ShellTakeoverMode,
    shell_exe_path: &Path,
    journal: &RestoreJournal,
) -> Result<ShellTakeoverReport, Win11Error> {
    let mut state = RestoreJournalState {
        active_session: true,
        takeover_mode: mode,
        ..RestoreJournalState::default()
    };

    if mode == ShellTakeoverMode::PureShell {
        validate_pure_shell_binary(shell_exe_path)?;
        state.original_winlogon_shell = read_hkcu_winlogon_shell()?;
        state.modified_winlogon_shell = true;
    }

    // Journal BEFORE mutating any Windows UI or registry keys.
    journal.record(&state)?;

    let (primary_cloaked, secondary_count) = cloak_windows_taskbars_impl();
    state.primary_taskbar_was_visible = primary_cloaked;
    state.secondary_taskbars_cloaked = secondary_count;

    let mut winlogon_updated = false;
    if mode == ShellTakeoverMode::PureShell {
        let exe_str = shell_exe_path.to_string_lossy();
        write_hkcu_winlogon_shell(&exe_str)?;
        winlogon_updated = true;
    }

    journal.record(&state)?;
    info!(
        ?mode,
        primary_cloaked,
        secondary_count,
        winlogon_updated,
        "engaged Halcyon Windows 11 shell takeover"
    );

    Ok(ShellTakeoverReport {
        mode,
        primary_taskbar_cloaked: primary_cloaked,
        secondary_taskbars_cloaked: secondary_count,
        winlogon_shell_updated: winlogon_updated,
    })
}

/// Restores 100% of stock Windows 11 UI (taskbars, workarea broadcast, and `Winlogon\Shell`).
/// Safe to invoke repeatedly during normal disable, crash recovery, or `Ctrl+Shift+Alt+R` panic.
pub fn emergency_restore_windows_shell(journal: &RestoreJournal) -> Result<(), Win11Error> {
    let saved = journal.load().unwrap_or(None);

    if let Some(ref state) = saved {
        for &hwnd_id in &state.cloaked_workspace_hwnds {
            let _ = crate::wm_hooks::set_window_workspace_cloaked(hwnd_id, false);
            crate::wm_hooks::sync_window_dwm_chrome(hwnd_id, None, false);
        }
        if state.desktop_icons_were_visible {
            let _ = crate::system_toggles::set_desktop_icons_visible(true);
        }
    }

    restore_windows_taskbars_impl();

    if let Some(state) = saved.filter(|s| s.modified_winlogon_shell) {
        let restore_value = state
            .original_winlogon_shell
            .as_deref()
            .unwrap_or("explorer.exe");
        if let Err(err) = write_hkcu_winlogon_shell(restore_value) {
            warn!(error = %err, "failed to restore HKCU Winlogon\\Shell during emergency restore");
        }
    }

    broadcast_setting_change_impl();
    journal.mark_restored()?;
    info!("restored stock Windows 11 taskbar and shell state cleanly");
    Ok(())
}

/// Launches a standard Windows File Explorer folder window even when Pure Shell Mode is active.
pub fn launch_file_explorer_window() -> Result<(), Win11Error> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg("/factory,{75dff2b7-6936-4c06-a8bb-676a7b00b24b}")
            .spawn()
            .map_err(|err| Win11Error::CommandFailed {
                program: "explorer.exe".to_string(),
                detail: err.to_string(),
            })?;
    }
    Ok(())
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn cloak_windows_taskbars_impl() -> (bool, usize) {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, IsWindowVisible, ShowWindow, SW_HIDE,
    };

    let primary_cls = to_wide_null("Shell_TrayWnd");
    let secondary_cls = to_wide_null("Shell_SecondaryTrayWnd");

    let mut primary_cloaked = false;
    let mut secondary_count = 0usize;

    // SAFETY: Win32 `FindWindowW`, `IsWindowVisible`, and `ShowWindow` accept valid null-terminated UTF-16 class strings and nullable HWND pointers.
    unsafe {
        let primary = FindWindowW(primary_cls.as_ptr(), null_mut());
        if !primary.is_null() {
            primary_cloaked = IsWindowVisible(primary) != 0;
            ShowWindow(primary, SW_HIDE);
        }

        let mut cursor = null_mut();
        loop {
            let next = FindWindowExW(null_mut(), cursor, secondary_cls.as_ptr(), null_mut());
            if next.is_null() {
                break;
            }
            ShowWindow(next, SW_HIDE);
            secondary_count += 1;
            cursor = next;
        }
    }

    (primary_cloaked, secondary_count)
}

#[cfg(not(windows))]
fn cloak_windows_taskbars_impl() -> (bool, usize) {
    (false, 0)
}

#[cfg(windows)]
fn restore_windows_taskbars_impl() {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, ShowWindow, SW_SHOW,
    };

    let primary_cls = to_wide_null("Shell_TrayWnd");
    let secondary_cls = to_wide_null("Shell_SecondaryTrayWnd");

    // SAFETY: Valid UTF-16 class names and nullable HWND traversal.
    unsafe {
        let primary = FindWindowW(primary_cls.as_ptr(), null_mut());
        if !primary.is_null() {
            ShowWindow(primary, SW_SHOW);
        }

        let mut cursor = null_mut();
        loop {
            let next = FindWindowExW(null_mut(), cursor, secondary_cls.as_ptr(), null_mut());
            if next.is_null() {
                break;
            }
            ShowWindow(next, SW_SHOW);
            cursor = next;
        }
    }
}

#[cfg(not(windows))]
fn restore_windows_taskbars_impl() {}

#[cfg(windows)]
fn broadcast_setting_change_impl() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    let area = to_wide_null("Environment");
    let mut result = 0usize;
    // SAFETY: Broadcasts non-blocking WM_SETTINGCHANGE with a 500ms timeout so hung windows cannot stall recovery.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            500,
            &mut result,
        );
    }
}

#[cfg(not(windows))]
fn broadcast_setting_change_impl() {}

#[cfg(windows)]
fn read_hkcu_winlogon_shell() -> Result<Option<String>, Win11Error> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_VALUE_TYPE,
    };

    let subkey = to_wide_null(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon");
    let value_name = to_wide_null("Shell");
    let mut hkey: HKEY = null_mut();

    // SAFETY: Opens HKCU Winlogon key read-only and closes handle unconditionally before returning.
    unsafe {
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        );
        if status != ERROR_SUCCESS {
            return Ok(None);
        }

        let mut reg_type: REG_VALUE_TYPE = 0;
        let mut byte_len: u32 = 0;
        let query_len = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            &mut reg_type,
            null_mut(),
            &mut byte_len,
        );
        if query_len != ERROR_SUCCESS || byte_len == 0 {
            RegCloseKey(hkey);
            return Ok(None);
        }

        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let query_val = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            &mut byte_len,
        );
        RegCloseKey(hkey);

        if query_val != ERROR_SUCCESS {
            return Ok(None);
        }

        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(Some(String::from_utf16_lossy(&buf[..end])))
    }
}

#[cfg(not(windows))]
fn read_hkcu_winlogon_shell() -> Result<Option<String>, Win11Error> {
    Ok(None)
}

#[cfg(windows)]
fn write_hkcu_winlogon_shell(value: &str) -> Result<(), Win11Error> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
    };

    let subkey = to_wide_null(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon");
    let value_name = to_wide_null("Shell");
    let wide_val = to_wide_null(value);
    let mut hkey: HKEY = null_mut();

    // SAFETY: Opens HKCU Winlogon key for writing a null-terminated REG_SZ string and closes the handle.
    unsafe {
        let open_status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if open_status != ERROR_SUCCESS {
            return Err(Win11Error::Win32 {
                api: "RegOpenKeyExW(Winlogon)",
                code: open_status,
            });
        }

        let byte_len = (wide_val.len() * std::mem::size_of::<u16>()) as u32;
        let set_status = RegSetValueExW(
            hkey,
            value_name.as_ptr(),
            0,
            REG_SZ,
            wide_val.as_ptr().cast::<u8>(),
            byte_len,
        );
        RegCloseKey(hkey);

        if set_status != ERROR_SUCCESS {
            return Err(Win11Error::Win32 {
                api: "RegSetValueExW(Shell)",
                code: set_status,
            });
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_hkcu_winlogon_shell(_value: &str) -> Result<(), Win11Error> {
    Ok(())
}
