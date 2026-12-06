//! Native Win32 `.exe` / `.lnk` / `HWND` 32-bit RGBA application icon extractor & cache.
//!
//! Feeds full-color application icons directly into `halcyon-ui::SpriteAtlas` so the Dock,
//! Command Launcher, and `Win+Tab` Overview render authentic Windows 11 app icons alongside
//! Halcyon's uniform-stroke geometric vector icons, with zero GDI/HICON handle leaks.

use std::collections::HashMap;
use std::path::Path;

/// Extracted 32-bit straight RGBA icon pixel buffer ready for GPU `SpriteAtlas` upload.
#[derive(Debug, Clone)]
pub struct ExtractedRgbaIcon {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Deduplicated cache extracting native Windows application icons at most once per target path or HWND.
#[derive(Debug, Default)]
pub struct Win32IconExtractor {
    cache: HashMap<String, Option<ExtractedRgbaIcon>>,
}

impl Win32IconExtractor {
    /// Creates an empty icon extractor cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
        }
    }

    /// Extracts (or returns cached) 32-bit RGBA icon for an `.exe` / `.lnk` file path via `SHGetFileInfoW`.
    pub fn extract_for_path(&mut self, path: &Path) -> Option<&ExtractedRgbaIcon> {
        let key = format!("path:{}", path.to_string_lossy().to_ascii_lowercase());
        if !self.cache.contains_key(&key) {
            let extracted = extract_icon_from_path_impl(path);
            self.cache.insert(key.clone(), extracted);
        }
        self.cache.get(&key).and_then(|o| o.as_ref())
    }

    /// Extracts (or returns cached) 32-bit RGBA icon for a live top-level `HWND` via `WM_GETICON` / class icon.
    pub fn extract_for_hwnd(&mut self, hwnd_id: usize) -> Option<&ExtractedRgbaIcon> {
        if hwnd_id == 0 {
            return None;
        }
        let key = format!("hwnd:{hwnd_id}");
        if !self.cache.contains_key(&key) {
            let extracted = extract_icon_from_hwnd_impl(hwnd_id);
            self.cache.insert(key.clone(), extracted);
        }
        self.cache.get(&key).and_then(|o| o.as_ref())
    }

    /// Returns total cached icon lookup keys (hits + negative misses).
    #[must_use]
    pub fn cached_count(&self) -> usize {
        self.cache.len()
    }
}

/// Converts top-down 32-bit BGRA pixels from Win32 `GetDIBits` into straight RGBA8,
/// promoting legacy zero-alpha GDI icons to opaque so icons never render invisible.
#[must_use]
pub fn bgra_to_rgba_with_legacy_alpha_fix(bgra: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bgra.len());
    let has_any_alpha = bgra.chunks_exact(4).any(|px| px[3] > 0);
    for px in bgra.chunks_exact(4) {
        let alpha = if has_any_alpha {
            px[3]
        } else if px[0] > 0 || px[1] > 0 || px[2] > 0 {
            255
        } else {
            0
        };
        out.push(px[2]);
        out.push(px[1]);
        out.push(px[0]);
        out.push(alpha);
    }
    out
}

#[cfg(windows)]
fn extract_icon_from_path_impl(path: &Path) -> Option<ExtractedRgbaIcon> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::UI::Shell::{
        SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let path_str = path.to_string_lossy();
    if path_str.is_empty() || path_str.contains(':') && !path.exists() {
        return None;
    }
    let wide: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `SHFILEINFOW` is a plain C POD struct safely zero-initialized before `SHGetFileInfoW`.
    let mut shfi: SHFILEINFOW = unsafe { zeroed() };

    // SAFETY: Calls `SHGetFileInfoW` with valid null-terminated UTF-16 path and destroys returned `HICON` before returning.
    unsafe {
        let res = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.is_null() {
            return None;
        }
        let icon = hicon_to_rgba(shfi.hIcon);
        DestroyIcon(shfi.hIcon);
        icon
    }
}

#[cfg(not(windows))]
fn extract_icon_from_path_impl(_path: &Path) -> Option<ExtractedRgbaIcon> {
    None
}

#[cfg(windows)]
fn extract_icon_from_hwnd_impl(hwnd_id: usize) -> Option<ExtractedRgbaIcon> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassLongPtrW, IsWindow, SendMessageTimeoutW, GCLP_HICON, HICON, ICON_BIG, ICON_SMALL2,
        SMTO_ABORTIFHUNG, WM_GETICON,
    };

    let hwnd = hwnd_id as HWND;
    // SAFETY: Validates HWND and queries its non-owning `HICON` via timeout-bounded `SendMessageTimeoutW` / class fallback.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return None;
        }
        let mut hicon_raw: usize = 0;
        let _ = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            ICON_BIG as usize,
            0,
            SMTO_ABORTIFHUNG,
            35,
            &mut hicon_raw,
        );
        if hicon_raw == 0 {
            let _ = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                ICON_SMALL2 as usize,
                0,
                SMTO_ABORTIFHUNG,
                35,
                &mut hicon_raw,
            );
        }
        if hicon_raw == 0 {
            hicon_raw = GetClassLongPtrW(hwnd, GCLP_HICON);
        }
        if hicon_raw == 0 {
            return None;
        }
        // Note: `WM_GETICON` / `GetClassLongPtrW` return borrowed window icons — never call `DestroyIcon` on them.
        hicon_to_rgba(hicon_raw as HICON)
    }
}

#[cfg(not(windows))]
fn extract_icon_from_hwnd_impl(_hwnd_id: usize) -> Option<ExtractedRgbaIcon> {
    None
}

#[cfg(windows)]
fn hicon_to_rgba(hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<ExtractedRgbaIcon> {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, RGBQUAD,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    if hicon.is_null() {
        return None;
    }

    // SAFETY: `GetIconInfo` creates owned GDI bitmaps (`hbmColor`/`hbmMask`) which are unconditionally deleted before returning.
    unsafe {
        let mut info: ICONINFO = zeroed();
        if GetIconInfo(hicon, &mut info) == 0 {
            return None;
        }

        let result = (|| -> Option<ExtractedRgbaIcon> {
            if info.hbmColor.is_null() {
                return None;
            }
            let mut bmp: BITMAP = zeroed();
            if GetObjectW(
                info.hbmColor as *mut c_void,
                size_of::<BITMAP>() as i32,
                &mut bmp as *mut BITMAP as *mut c_void,
            ) == 0
            {
                return None;
            }
            let w = bmp.bmWidth.clamp(1, 256) as u32;
            let h = bmp.bmHeight.abs().clamp(1, 256) as u32;

            let hdc = GetDC(null_mut());
            if hdc.is_null() {
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // Top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD {
                    rgbBlue: 0,
                    rgbGreen: 0,
                    rgbRed: 0,
                    rgbReserved: 0,
                }],
            };

            let mut bgra = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                hdc,
                info.hbmColor,
                0,
                h,
                bgra.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            ReleaseDC(null_mut(), hdc);

            if lines <= 0 {
                return None;
            }
            Some(ExtractedRgbaIcon {
                width: w,
                height: h,
                rgba: bgra_to_rgba_with_legacy_alpha_fix(&bgra),
            })
        })();

        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor as *mut c_void);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask as *mut c_void);
        }
        result
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn swizzles_bgra_to_rgba_and_fixes_legacy_zero_alpha_icons() {
        let legacy = [10u8, 20, 30, 0, 0, 0, 0, 0];
        let rgba = bgra_to_rgba_with_legacy_alpha_fix(&legacy);
        assert_eq!(rgba, vec![30, 20, 10, 255, 0, 0, 0, 0]);

        let modern = [10u8, 20, 30, 128, 0, 0, 0, 0];
        let rgba2 = bgra_to_rgba_with_legacy_alpha_fix(&modern);
        assert_eq!(rgba2, vec![30, 20, 10, 128, 0, 0, 0, 0]);
    }
}
