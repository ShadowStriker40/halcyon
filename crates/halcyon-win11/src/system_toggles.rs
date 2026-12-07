//! Windows 11 Utilities Drawer system toggles (Desktop Icons visibility, Quick Settings URIs)
//! and lightweight Screen Recorder controller (`ffmpeg` desktop capture with graceful fallback).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use chrono::Local;
use tracing::{info, warn};

/// Queries whether stock Windows Desktop Icons (`SysListView32`) are currently visible.
#[must_use]
pub fn is_desktop_icons_visible() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        if let Some(hwnd) = find_desktop_listview_hwnd() {
            // SAFETY: `hwnd` was just located via `FindWindowExW`.
            return unsafe { IsWindowVisible(hwnd) != 0 };
        }
        true
    }

    #[cfg(not(windows))]
    {
        true
    }
}

/// Shows or hides stock Windows Desktop Icons (`SysListView32` inside `Progman`/`WorkerW`).
pub fn set_desktop_icons_visible(visible: bool) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOW};
        if let Some(hwnd) = find_desktop_listview_hwnd() {
            // SAFETY: `ShowWindow` safely toggles visibility of the Explorer desktop icon listview.
            unsafe {
                ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
            return true;
        }
        false
    }

    #[cfg(not(windows))]
    {
        let _ = visible;
        false
    }
}

/// Opens the native Windows 11 Settings URI for a hardware quick toggle (`wifi`, `bluetooth`, `nightlight`, `hotspot`).
pub fn open_windows_quick_setting_uri(slug: &str) -> bool {
    let uri = match slug.trim().to_ascii_lowercase().as_str() {
        "wifi" => "ms-settings:network-wifi",
        "bluetooth" => "ms-settings:bluetooth",
        "nightlight" => "ms-settings:nightlight",
        "hotspot" => "ms-settings:network-mobilehotspot",
        "display" => "ms-settings:display",
        "sound" => "ms-settings:sound",
        _ => return false,
    };
    crate::app_indexer::launch_shell_target(uri)
}

#[cfg(windows)]
fn find_desktop_listview_hwnd() -> Option<windows_sys::Win32::Foundation::HWND> {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};

    let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let progman_cls = to_wide("Progman");
    let worker_cls = to_wide("WorkerW");
    let defview_cls = to_wide("SHELLDLL_DefView");
    let listview_cls = to_wide("SysListView32");

    // SAFETY: Standard read-only `FindWindowW`/`FindWindowExW` traversal over Explorer's desktop hierarchy.
    unsafe {
        let progman = FindWindowW(progman_cls.as_ptr(), null_mut());
        if !progman.is_null() {
            let defview = FindWindowExW(progman, null_mut(), defview_cls.as_ptr(), null_mut());
            if !defview.is_null() {
                let lv = FindWindowExW(defview, null_mut(), listview_cls.as_ptr(), null_mut());
                if !lv.is_null() {
                    return Some(lv);
                }
            }
        }
        let mut worker = null_mut();
        loop {
            worker = FindWindowExW(null_mut(), worker, worker_cls.as_ptr(), null_mut());
            if worker.is_null() {
                break;
            }
            let defview = FindWindowExW(worker, null_mut(), defview_cls.as_ptr(), null_mut());
            if !defview.is_null() {
                let lv = FindWindowExW(defview, null_mut(), listview_cls.as_ptr(), null_mut());
                if !lv.is_null() {
                    return Some(lv);
                }
            }
        }
        None
    }
}

/// Manages active desktop screen recording sessions launched from the Utilities Drawer.
pub struct ScreenRecorderController {
    child: Option<Child>,
    started_at: Option<Instant>,
    active_output: Option<PathBuf>,
    last_saved_path: Option<PathBuf>,
    fps: u32,
}

impl Default for ScreenRecorderController {
    fn default() -> Self {
        Self::new(60)
    }
}

impl ScreenRecorderController {
    /// Initializes a recorder controller configured to `fps` (`30` or `60`).
    #[must_use]
    pub fn new(fps: u32) -> Self {
        Self {
            child: None,
            started_at: None,
            active_output: None,
            last_saved_path: None,
            fps: fps.clamp(15, 120),
        }
    }

    /// Updates capture FPS (`30` / `60`).
    pub fn set_fps(&mut self, fps: u32) {
        self.fps = fps.clamp(15, 120);
    }

    /// Returns configured capture FPS.
    #[must_use]
    pub const fn fps(&self) -> u32 {
        self.fps
    }

    /// Returns whether a recording session is actively running.
    #[must_use]
    pub fn is_recording(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(_)) = child.try_wait() {
                self.child = None;
                self.started_at = None;
                self.last_saved_path = self.active_output.take();
                return false;
            }
            true
        } else {
            false
        }
    }

    /// Elapsed recording duration in seconds (`0` when idle).
    #[must_use]
    pub fn elapsed_secs(&self) -> u32 {
        self.started_at
            .map(|s| s.elapsed().as_secs() as u32)
            .unwrap_or(0)
    }

    /// Path of the most recently completed capture file.
    #[must_use]
    pub fn last_saved_path(&self) -> Option<&Path> {
        self.last_saved_path.as_deref()
    }

    /// Starts or stops desktop recording into `recordings_dir`.
    /// Uses `ffmpeg` `gdigrab` when available on `PATH`; falls back to Windows Snipping Tool capture URI.
    pub fn toggle_recording(&mut self, recordings_dir: &Path) -> bool {
        if self.is_recording() {
            self.stop_recording();
            return false;
        }
        let _ = std::fs::create_dir_all(recordings_dir);
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let output = recordings_dir.join(format!("Halcyon-Capture-{stamp}.mp4"));

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-y",
            "-f",
            "gdigrab",
            "-framerate",
            &self.fps.to_string(),
            "-i",
            "desktop",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let spawn_res = cmd.spawn();

        match spawn_res {
            Ok(child) => {
                info!(path = %output.display(), fps = self.fps, "started ffmpeg desktop recording");
                self.child = Some(child);
                self.started_at = Some(Instant::now());
                self.active_output = Some(output);
                true
            }
            Err(err) => {
                warn!(error = %err, "ffmpeg not found on PATH — opening Windows Screen Capture overlay");
                let _ = crate::app_indexer::launch_shell_target("ms-screenclip:");
                false
            }
        }
    }

    /// Cleanly finalizes an active recording (sending `q` to `ffmpeg` stdin before terminating).
    pub fn stop_recording(&mut self) {
        if let Some(mut child) = self.child.take() {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(b"q\n");
                let _ = stdin.flush();
            }
            std::thread::sleep(std::time::Duration::from_millis(180));
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
            }
            let _ = child.wait();
            self.last_saved_path = self.active_output.take();
            self.started_at = None;
            info!(path = ?self.last_saved_path, "stopped desktop screen recording");
        }
    }
}

impl Drop for ScreenRecorderController {
    fn drop(&mut self) {
        self.stop_recording();
    }
}
