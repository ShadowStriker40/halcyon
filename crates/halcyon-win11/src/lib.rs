//! `halcyon-win11` — Safe Rust Windows 11 OS integration layer.
//!
//! All Win32/WinRT FFI calls in Halcyon are strictly isolated inside this crate behind
//! safe, testable APIs backed by the transactional `RestoreJournal` and isolated
//! `Ctrl + Shift + Alt + R` Panic Watchdog.

pub mod app_indexer;
pub mod audio_bridge;
pub mod clipboard;
pub mod conpty;
pub mod dwm_thumbnails;
pub mod error;
pub mod icon_cache;
pub mod input_hooks;
pub mod keepawake;
pub mod live_desktop;
pub mod media_gsmtc;
pub mod notifications_winrt;
pub mod osd_suppress;
pub mod overlay_window;
pub mod panic_hotkey;
pub mod power_game;
pub mod priority_boot;
pub mod restore_journal;
pub mod screen_capture;
pub mod shell_cloak;
pub mod studio_window;
pub mod system_toggles;
pub mod touchpad;
pub mod windows_hello;
pub mod wm_hooks;
pub mod workarea;

pub use app_indexer::{
    apply_desktop_wallpaper, discover_installed_apps, discover_local_wallpapers, launch_app_entry,
    launch_shell_target, InstalledAppEntry, LocalWallpaperEntry,
};
pub use audio_bridge::WasapiAudioBridge;
pub use clipboard::{
    read_clipboard_text, write_clipboard_text, ClipboardEntry, ClipboardHistoryManager,
};
pub use conpty::{
    AnsiTerminalBuffer, ConPtyTerminalSession, TerminalGridSnapshot, TerminalLine, TerminalSpan,
};
pub use dwm_thumbnails::{fit_thumbnail_rect, DwmThumbnailManager, DwmThumbnailSlot};
pub use error::Win11Error;
pub use icon_cache::{bgra_to_rgba_with_legacy_alpha_fix, ExtractedRgbaIcon, Win32IconExtractor};
pub use input_hooks::{GlobalHotkeyAction, GlobalInputHook, KeyChord, WmHotkeyDirection};
pub use keepawake::{KeepAwakeController, KeepAwakeDuration};
pub use live_desktop::{
    activate_or_toggle_window, enumerate_running_windows, minimize_all_windows,
    primary_lang_id_to_code, query_keyboard_lock_status, KeyboardLockStatus, RunningWindowEntry,
    SystemTelemetryPoller,
};
pub use media_gsmtc::{GsmtcMediaBridge, MediaTransportCommand};
pub use notifications_winrt::{NotificationAccessState, WinRtNotificationBridge};
pub use osd_suppress::{
    is_compact_win11_osd_rect, DisplayBrightnessController, NativeOsdSuppressor,
};
pub use overlay_window::{ModifiersState, OverlayWindow, PointerButton, ShellInputEvent};
pub use panic_hotkey::{PanicWatchdog, PANIC_HOTKEY_ID};
pub use power_game::{
    classify_rect_against_monitors, detect_foreground_workload, query_power_source,
};
pub use priority_boot::{
    configure_fast_boot_process, generate_boot_task_xml, register_boot_task, unregister_boot_task,
    BOOT_TASK_NAME,
};
pub use restore_journal::{RestoreJournal, RestoreJournalState, SavedMonitorWorkArea};
pub use screen_capture::{
    capture_monitor_rgba, copy_rgba_to_clipboard, launch_visual_lens_with_capture,
    pack_cf_dib_bytes, recognize_text_winrt_ocr, save_screenshot_and_copy, CapturedFrameRgba,
};
pub use shell_cloak::{
    emergency_restore_windows_shell, engage_takeover, launch_file_explorer_window,
    validate_pure_shell_binary, ShellTakeoverReport,
};
pub use studio_window::{
    attach_parent_console_if_needed, focus_existing_studio_window, is_boot_task_registered,
    is_halcyon_shell_running, request_halcyon_shell_stop, spawn_halcyon_shell_daemon,
    spawn_halcyon_studio_app, StudioWindow, StudioWindowEvent, STUDIO_WINDOW_CLASS,
};
pub use system_toggles::{
    is_desktop_icons_visible, open_windows_quick_setting_uri, set_desktop_icons_visible,
    ScreenRecorderController,
};
pub use touchpad::{
    parse_ptp_hid_report_heuristic, TouchpadContactFrame, TouchpadGesture,
    TouchpadGestureRecognizer,
};
pub use windows_hello::{
    execute_session_power_op, format_uptime_secs, query_system_uptime_compact,
    query_user_idle_seconds, HelloAvailability, HelloVerifyOutcome, SessionPowerOp,
    WindowsHelloVerifier,
};
pub use wm_hooks::{
    apply_window_geometries_batch, enumerate_detailed_windows, inspect_manageable_window,
    perform_window_control, rgb_to_colorref, set_window_workspace_cloaked, sync_window_dwm_chrome,
    WindowControlOp, WindowDetailedInfo, WmEventBridge, WmOsEvent,
};
pub use workarea::{
    apply_primary_workarea, compute_halcyon_workarea, enumerate_monitors, MonitorInfo, PixelRect,
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_config::{BarConfig, FrameConfig, ScreenEdge, ShellTakeoverMode};
    use halcyon_gpu::WorkloadState;
    use std::path::Path;
    use tempfile::TempDir;

    #[test]
    fn restore_journal_tracks_unclean_crash_and_clean_recovery() {
        let tmp = TempDir::new().unwrap();
        let journal = RestoreJournal::new(tmp.path().join("restore-journal.json"));
        assert!(!journal.needs_crash_recovery().unwrap());

        let state = RestoreJournalState {
            active_session: true,
            takeover_mode: ShellTakeoverMode::DeepCloak,
            primary_taskbar_was_visible: true,
            secondary_taskbars_cloaked: 1,
            ..RestoreJournalState::default()
        };
        journal.record(&state).unwrap();
        assert!(journal.needs_crash_recovery().unwrap());

        journal.mark_restored().unwrap();
        assert!(!journal.needs_crash_recovery().unwrap());
    }

    #[test]
    fn pure_shell_guard_refuses_nonexistent_executable() {
        let missing = Path::new("C:/definitely/missing/halcyon-shell.exe");
        let err = validate_pure_shell_binary(missing).unwrap_err();
        assert!(matches!(err, Win11Error::MissingShellExecutable(_)));
    }

    #[test]
    fn workarea_reserves_frame_and_bar_with_dpi_scaling() {
        let monitor = MonitorInfo {
            device_name: r"\\.\DISPLAY1".to_string(),
            bounds: PixelRect::new(0, 0, 2560, 1440),
            work_area: PixelRect::new(0, 0, 2560, 1400),
            is_primary: true,
        };
        let frame = FrameConfig {
            enabled: true,
            thickness_px: 8.0,
            reserve_workarea: true,
            ..FrameConfig::default()
        };
        let bar = BarConfig {
            enabled: true,
            edge: ScreenEdge::Left,
            thickness_px: 44.0,
            ..BarConfig::default()
        };

        let wa = compute_halcyon_workarea(&monitor, &frame, &bar, 1.5);
        assert_eq!(wa.left, 66); // 44 * 1.5
        assert_eq!(wa.top, 12); // 8 * 1.5
        assert_eq!(wa.right, 2560 - 12);
        assert_eq!(wa.bottom, 1440 - 12);
    }

    #[test]
    fn boot_task_xml_escapes_paths_and_sets_logon_trigger() {
        let xml = generate_boot_task_xml(
            Path::new(r"C:\Program Files\Halcyon & Shell\halcyon-shell.exe"),
            "--enable --high-priority",
        );
        assert!(xml.contains("<LogonTrigger>"));
        assert!(xml.contains("<Priority>4</Priority>"));
        assert!(xml.contains("Halcyon &amp; Shell"));
    }

    #[test]
    fn fullscreen_classifier_detects_edge_to_edge_window() {
        let monitors = vec![MonitorInfo {
            device_name: "DISPLAY1".to_string(),
            bounds: PixelRect::new(0, 0, 1920, 1080),
            work_area: PixelRect::new(0, 0, 1920, 1040),
            is_primary: true,
        }];
        assert_eq!(
            classify_rect_against_monitors(PixelRect::new(0, 0, 1920, 1080), &monitors),
            WorkloadState::FullscreenApp
        );
        assert_eq!(
            classify_rect_against_monitors(PixelRect::new(100, 100, 1400, 900), &monitors),
            WorkloadState::Desktop
        );
    }

    #[test]
    fn keepawake_controller_tracks_timed_expiry_cleanly() {
        use std::time::{Duration, Instant};

        let mut ka = KeepAwakeController::new();
        let t0 = Instant::now();
        assert!(!ka.is_enabled());

        ka.enable(KeepAwakeDuration::Minutes(15), t0);
        assert!(ka.is_enabled());
        assert!(
            ka.remaining(t0 + Duration::from_secs(60)).unwrap() >= Duration::from_secs(14 * 60)
        );
        assert!(!ka.tick(t0 + Duration::from_secs(10 * 60)));
        assert!(ka.is_enabled());

        assert!(ka.tick(t0 + Duration::from_secs(15 * 60 + 1)));
        assert!(!ka.is_enabled());
        assert!(ka.remaining(t0 + Duration::from_secs(16 * 60)).is_none());
    }

    #[test]
    fn keyboard_primary_lang_id_maps_known_codes() {
        assert_eq!(primary_lang_id_to_code(0x09), "EN");
        assert_eq!(primary_lang_id_to_code(0x11), "JA");
        assert_eq!(primary_lang_id_to_code(0x45), "BN");
        assert_eq!(primary_lang_id_to_code(0xFF), "KB");
    }
}
