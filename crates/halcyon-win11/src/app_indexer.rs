//! Fast Windows 11 Start Menu application indexer, launcher (`ShellExecuteW`),
//! local wallpaper catalog discovery, and desktop wallpaper setter (`SPI_SETDESKWALLPAPER`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Single indexed Windows application or shell utility surfaced in the Command Launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledAppEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub target: PathBuf,
    pub is_builtin_uri: bool,
}

/// Discovered local wallpaper image surfaced in Halcyon's 3-Layout Wallpaper Switcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalWallpaperEntry {
    pub name: String,
    pub path: PathBuf,
    pub category: String,
    pub is_animated: bool,
}

/// Scans Windows Start Menu `Programs` directories and appends core Windows utilities for instant search.
#[must_use]
pub fn discover_installed_apps() -> Vec<InstalledAppEntry> {
    let mut apps = Vec::new();
    let mut seen_names = BTreeSet::new();

    let builtin = [
        (
            "windows-terminal",
            "Windows Terminal",
            "System",
            "wt.exe",
            false,
        ),
        (
            "file-explorer",
            "File Explorer",
            "System",
            "explorer.exe",
            false,
        ),
        (
            "powershell",
            "PowerShell",
            "Developer",
            "powershell.exe",
            false,
        ),
        (
            "task-manager",
            "Task Manager",
            "System",
            "taskmgr.exe",
            false,
        ),
        ("notepad", "Notepad", "Utilities", "notepad.exe", false),
        ("calculator", "Calculator", "Utilities", "calc.exe", false),
        ("paint", "Paint", "Creative", "mspaint.exe", false),
        (
            "settings",
            "Windows Settings",
            "System",
            "ms-settings:",
            true,
        ),
    ];

    for (id, name, category, target, is_uri) in builtin {
        seen_names.insert(name.to_ascii_lowercase());
        apps.push(InstalledAppEntry {
            id: id.to_string(),
            name: name.to_string(),
            category: category.to_string(),
            target: PathBuf::from(target),
            is_builtin_uri: is_uri,
        });
    }

    let mut roots = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Ok(programdata) = std::env::var("PROGRAMDATA") {
        roots.push(
            PathBuf::from(programdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    for root in roots {
        scan_start_menu_dir(&root, &root, 0, &mut seen_names, &mut apps);
    }

    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    apps
}

fn scan_start_menu_dir(
    root: &Path,
    dir: &Path,
    depth: u8,
    seen: &mut BTreeSet<String>,
    out: &mut Vec<InstalledAppEntry>,
) {
    if depth > 4 || out.len() >= 400 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_start_menu_dir(root, &path, depth + 1, seen, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("lnk" | "exe" | "appref-ms")) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower_stem = stem.to_ascii_lowercase();
        if lower_stem.contains("uninstall") || lower_stem.contains("readme") {
            continue;
        }
        if !seen.insert(lower_stem.clone()) {
            continue;
        }
        let category = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .and_then(|rel| rel.components().next())
            .and_then(|c| c.as_os_str().to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Apps")
            .to_string();

        out.push(InstalledAppEntry {
            id: lower_stem.replace(' ', "-"),
            name: stem.to_string(),
            category,
            target: path,
            is_builtin_uri: false,
        });
    }
}

/// Launches an indexed `.lnk`, `.exe`, or URI cleanly via `ShellExecuteW` without blocking Halcyon.
pub fn launch_app_entry(entry: &InstalledAppEntry) -> bool {
    launch_shell_target(&entry.target.to_string_lossy())
}

/// Launches any executable, `.lnk` shortcut, folder path, or `ms-settings:` URI via Win32 `ShellExecuteW`.
pub fn launch_shell_target(target: &str) -> bool {
    #[cfg(windows)]
    {
        use std::ptr::null_mut;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: Valid null-terminated UTF-16 verb and target passed to `ShellExecuteW`.
        let res = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                null_mut(),
                null_mut(),
                SW_SHOWNORMAL,
            )
        };
        (res as usize) > 32
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        false
    }
}

/// Scans user wallpapers directory, Pictures, and stock Windows 11 wallpapers (`C:\Windows\Web\Wallpaper`).
#[must_use]
pub fn discover_local_wallpapers(custom_dir: Option<&Path>) -> Vec<LocalWallpaperEntry> {
    let mut dirs = Vec::new();
    if let Some(d) = custom_dir {
        dirs.push(("Custom", d.to_path_buf()));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(profile);
        dirs.push(("Pictures", p.join("Pictures").join("Wallpapers")));
        dirs.push(("Pictures", p.join("Pictures")));
    }
    dirs.push(("Windows", PathBuf::from(r"C:\Windows\Web\Wallpaper")));

    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (cat, dir) in dirs {
        scan_wallpaper_dir(&dir, cat, 0, &mut seen, &mut out);
    }
    out
}

fn scan_wallpaper_dir(
    dir: &Path,
    category: &str,
    depth: u8,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Vec<LocalWallpaperEntry>,
) {
    if depth > 2 || out.len() >= 120 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_wallpaper_dir(&path, category, depth + 1, seen, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        let is_animated = matches!(ext.as_deref(), Some("gif" | "mp4" | "webm"));
        let is_static = matches!(ext.as_deref(), Some("png" | "jpg" | "jpeg" | "webp"));
        if !is_static && !is_animated {
            continue;
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Wallpaper")
            .to_string();
        out.push(LocalWallpaperEntry {
            name,
            path,
            category: category.to_string(),
            is_animated,
        });
    }
}

/// Applies `image_path` as the active Windows 11 desktop wallpaper via `SystemParametersInfoW`.
pub fn apply_desktop_wallpaper(image_path: &Path) -> bool {
    if !image_path.is_file() {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
        };
        let mut wide: Vec<u16> = image_path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: Valid null-terminated UTF-16 path passed to `SystemParametersInfoW(SPI_SETDESKWALLPAPER)`.
        unsafe {
            SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                wide.as_mut_ptr().cast(),
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            ) != 0
        }
    }
    #[cfg(not(windows))]
    {
        let _ = image_path;
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn discover_installed_apps_always_includes_core_windows_entries() {
        let apps = discover_installed_apps();
        assert!(apps.iter().any(|a| a.id == "windows-terminal"));
        assert!(apps.iter().any(|a| a.id == "file-explorer"));
        assert!(apps.iter().any(|a| a.id == "settings"));
    }
}
