//! Win32 desktop region capture (`BitBlt` + `GetDIBits`), `CF_DIB` clipboard image export,
//! native Windows 11 Media OCR (`Windows::Media::Ocr::OcrEngine`), Visual Lens handoff,
//! and nearest-neighbor Color Picker magnifier loupe synthesis.

use std::path::{Path, PathBuf};

use chrono::Local;
use halcyon_theme::Rgba8;
use image::{ImageFormat, RgbaImage};

use crate::app_indexer::launch_shell_target;
use crate::error::Win11Error;
use crate::workarea::PixelRect;

/// Captured straight-RGBA8 frame buffer (top-down row-major) with desktop origin coordinates.
#[derive(Debug, Clone)]
pub struct CapturedFrameRgba {
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub rgba: Vec<u8>,
}

impl CapturedFrameRgba {
    /// Samples a single pixel safely (clamping out-of-bounds coordinates to image edges).
    #[must_use]
    pub fn sample_rgba(&self, x: u32, y: u32) -> Rgba8 {
        if self.width == 0 || self.height == 0 || self.rgba.len() < 4 {
            return Rgba8::rgb(12, 16, 24);
        }
        let cx = x.min(self.width.saturating_sub(1));
        let cy = y.min(self.height.saturating_sub(1));
        let idx = ((cy * self.width + cx) * 4) as usize;
        if idx + 3 >= self.rgba.len() {
            return Rgba8::rgb(12, 16, 24);
        }
        Rgba8::rgba(
            self.rgba[idx],
            self.rgba[idx + 1],
            self.rgba[idx + 2],
            self.rgba[idx + 3],
        )
    }

    /// Crops a sub-rectangle `(x, y, w, h)` clamped cleanly inside frame bounds.
    #[must_use]
    pub fn crop_region(&self, x: u32, y: u32, w: u32, h: u32) -> Option<Self> {
        if self.width == 0 || self.height == 0 || w == 0 || h == 0 {
            return None;
        }
        let x0 = x.min(self.width.saturating_sub(1));
        let y0 = y.min(self.height.saturating_sub(1));
        let x1 = x0.saturating_add(w).min(self.width);
        let y1 = y0.saturating_add(h).min(self.height);
        let cw = x1.saturating_sub(x0);
        let ch = y1.saturating_sub(y0);
        if cw == 0 || ch == 0 {
            return None;
        }

        let mut out = vec![0u8; (cw * ch * 4) as usize];
        for row in 0..ch {
            let src_off = (((y0 + row) * self.width + x0) * 4) as usize;
            let dst_off = ((row * cw) * 4) as usize;
            let row_len = (cw * 4) as usize;
            if src_off + row_len <= self.rgba.len() {
                out[dst_off..dst_off + row_len]
                    .copy_from_slice(&self.rgba[src_off..src_off + row_len]);
            }
        }
        Some(Self {
            width: cw,
            height: ch,
            origin_x: self.origin_x + x0 as i32,
            origin_y: self.origin_y + y0 as i32,
            rgba: out,
        })
    }

    /// Synthesizes a crisp nearest-neighbor magnified loupe bitmap (`(2*half_radius+1)*zoom` square)
    /// with subtle pixel grid lines and a high-contrast center target pixel reticle.
    #[must_use]
    pub fn build_magnifier_loupe(
        &self,
        cx: u32,
        cy: u32,
        half_radius: u32,
        pixel_zoom: u32,
        crosshair_rgb: [u8; 3],
    ) -> Self {
        let zoom = pixel_zoom.clamp(2, 16);
        let cells = half_radius.saturating_mul(2).saturating_add(1).clamp(5, 25);
        let dim = cells * zoom;
        let mut rgba = vec![0u8; (dim * dim * 4) as usize];
        let half_i = half_radius as i64;

        for gy in 0..cells {
            for gx in 0..cells {
                let sx = (cx as i64 + gx as i64 - half_i)
                    .clamp(0, self.width.saturating_sub(1) as i64) as u32;
                let sy = (cy as i64 + gy as i64 - half_i)
                    .clamp(0, self.height.saturating_sub(1) as i64) as u32;
                let px = self.sample_rgba(sx, sy);
                let is_center = gx == half_radius && gy == half_radius;

                for dy in 0..zoom {
                    for dx in 0..zoom {
                        let ox = gx * zoom + dx;
                        let oy = gy * zoom + dy;
                        let idx = ((oy * dim + ox) * 4) as usize;
                        let is_border = dx == 0 || dy == 0;
                        let is_center_edge =
                            is_center && (dx == 0 || dy == 0 || dx + 1 == zoom || dy + 1 == zoom);

                        if is_center_edge {
                            rgba[idx] = crosshair_rgb[0];
                            rgba[idx + 1] = crosshair_rgb[1];
                            rgba[idx + 2] = crosshair_rgb[2];
                            rgba[idx + 3] = 255;
                        } else if is_border && zoom >= 5 {
                            rgba[idx] = ((u16::from(px.r) * 3 + 32) / 4).min(255) as u8;
                            rgba[idx + 1] = ((u16::from(px.g) * 3 + 32) / 4).min(255) as u8;
                            rgba[idx + 2] = ((u16::from(px.b) * 3 + 32) / 4).min(255) as u8;
                            rgba[idx + 3] = 255;
                        } else {
                            rgba[idx] = px.r;
                            rgba[idx + 1] = px.g;
                            rgba[idx + 2] = px.b;
                            rgba[idx + 3] = 255;
                        }
                    }
                }
            }
        }

        Self {
            width: dim,
            height: dim,
            origin_x: cx as i32,
            origin_y: cy as i32,
            rgba,
        }
    }

    /// Saves this RGBA8 frame to disk as a lossless PNG file.
    pub fn save_png(&self, path: &Path) -> Result<(), Win11Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Win11Error::JournalIo {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let Some(img) = RgbaImage::from_raw(self.width, self.height, self.rgba.clone()) else {
            return Err(Win11Error::CommandFailed {
                program: "screen_capture::save_png".to_string(),
                detail: "invalid RGBA buffer dimensions".to_string(),
            });
        };
        img.save_with_format(path, ImageFormat::Png)
            .map_err(|e| Win11Error::CommandFailed {
                program: "screen_capture::save_png".to_string(),
                detail: e.to_string(),
            })
    }
}

/// Captures live Windows 11 desktop pixels within `bounds` via Win32 GDI `BitBlt` + `GetDIBits`.
pub fn capture_monitor_rgba(bounds: PixelRect) -> Result<CapturedFrameRgba, Win11Error> {
    let w = bounds.width().max(1) as u32;
    let h = bounds.height().max(1) as u32;

    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::mem::size_of;
        use std::ptr::null_mut;
        use windows_sys::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            DIB_RGB_COLORS, RGBQUAD, SRCCOPY,
        };

        // SAFETY: Allocates compatible GDI DC/bitmap matching `bounds`, blits desktop pixels,
        // reads top-down 32-bit BGRA rows into an owned buffer, and releases every GDI handle.
        let bgra = unsafe {
            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return Err(Win11Error::Win32 {
                    api: "GetDC(NULL)",
                    code: 1,
                });
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
                return Err(Win11Error::Win32 {
                    api: "CreateCompatibleDC",
                    code: 2,
                });
            }
            let bmp = CreateCompatibleBitmap(screen_dc, w as i32, h as i32);
            if bmp.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(null_mut(), screen_dc);
                return Err(Win11Error::Win32 {
                    api: "CreateCompatibleBitmap",
                    code: 3,
                });
            }

            let prev_obj = SelectObject(mem_dc, bmp);
            let blt_ok = BitBlt(
                mem_dc,
                0,
                0,
                w as i32,
                h as i32,
                screen_dc,
                bounds.left,
                bounds.top,
                SRCCOPY,
            );

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // Top-down scanlines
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

            let mut buf = vec![0u8; (w * h * 4) as usize];
            let scanlines = if blt_ok != 0 {
                GetDIBits(
                    mem_dc,
                    bmp,
                    0,
                    h,
                    buf.as_mut_ptr() as *mut c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };

            SelectObject(mem_dc, prev_obj);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);

            if blt_ok == 0 || scanlines == 0 {
                return Err(Win11Error::Win32 {
                    api: "BitBlt/GetDIBits",
                    code: 4,
                });
            }
            buf
        };

        let mut rgba = vec![0u8; bgra.len()];
        for (dst, src) in rgba.chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }

        Ok(CapturedFrameRgba {
            width: w,
            height: h,
            origin_x: bounds.left,
            origin_y: bounds.top,
            rgba,
        })
    }

    #[cfg(not(windows))]
    {
        Ok(CapturedFrameRgba {
            width: w,
            height: h,
            origin_x: bounds.left,
            origin_y: bounds.top,
            rgba: vec![20u8; (w * h * 4) as usize],
        })
    }
}

/// Packs an RGBA8 image into a standard Win32 `CF_DIB` (`BITMAPINFOHEADER` + bottom-up 32-bit BGRX) byte blob.
#[must_use]
pub fn pack_cf_dib_bytes(frame: &CapturedFrameRgba) -> Vec<u8> {
    let header_size = 40usize;
    let pixel_bytes = (frame.width as usize)
        .saturating_mul(frame.height as usize)
        .saturating_mul(4);
    let mut out = Vec::with_capacity(header_size + pixel_bytes);

    out.extend_from_slice(&(header_size as u32).to_le_bytes()); // biSize
    out.extend_from_slice(&(frame.width as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&(frame.height as i32).to_le_bytes()); // biHeight (positive = bottom-up DIB)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_stride = (frame.width as usize) * 4;
    for row in (0..frame.height as usize).rev() {
        let start = row * row_stride;
        let end = start + row_stride;
        if end <= frame.rgba.len() {
            for px in frame.rgba[start..end].chunks_exact(4) {
                out.push(px[2]); // B
                out.push(px[1]); // G
                out.push(px[0]); // R
                out.push(px[3]); // A
            }
        }
    }
    out
}

/// Copies `frame` to the Windows 11 system clipboard as `CF_DIB` so `Ctrl+V` pastes immediately.
pub fn copy_rgba_to_clipboard(frame: &CapturedFrameRgba) -> bool {
    if frame.width == 0 || frame.height == 0 {
        return false;
    }

    #[cfg(windows)]
    {
        use std::ptr::{copy_nonoverlapping, null_mut};
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };

        const CF_DIB: u32 = 8;
        let dib = pack_cf_dib_bytes(frame);

        // SAFETY: Allocates movable global memory, copies valid DIB bytes, and transfers ownership
        // to the Windows clipboard on `SetClipboardData` success (freeing on error).
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return false;
            }
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, dib.len());
            if hmem.is_null() {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(hmem) as *mut u8;
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                CloseClipboard();
                return false;
            }
            copy_nonoverlapping(dib.as_ptr(), ptr, dib.len());
            let _ = GlobalUnlock(hmem);
            let res = SetClipboardData(CF_DIB, hmem);
            if res.is_null() {
                let _ = GlobalFree(hmem);
                CloseClipboard();
                return false;
            }
            CloseClipboard();
            true
        }
    }

    #[cfg(not(windows))]
    {
        let _ = pack_cf_dib_bytes(frame);
        true
    }
}

/// Runs native Windows 11 Media OCR (`Windows::Media::Ocr::OcrEngine`) over an RGBA8 region.
pub fn recognize_text_winrt_ocr(frame: &CapturedFrameRgba) -> Result<String, Win11Error> {
    if frame.width == 0 || frame.height == 0 {
        return Ok(String::new());
    }

    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Globalization::Language;
        use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
        use windows::Media::Ocr::OcrEngine;
        use windows::Storage::Streams::DataWriter;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        let mut bgra = Vec::with_capacity(frame.rgba.len());
        for px in frame.rgba.chunks_exact(4) {
            bgra.push(px[2]);
            bgra.push(px[1]);
            bgra.push(px[0]);
            bgra.push(255);
        }

        // SAFETY: Initializes COM MTA on the calling worker thread and uninitializes before return.
        let com_inited = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };

        let result = (|| -> Result<String, String> {
            let writer = DataWriter::new().map_err(|e| format!("DataWriter::new: {e}"))?;
            writer
                .WriteBytes(&bgra)
                .map_err(|e| format!("DataWriter::WriteBytes: {e}"))?;
            let ibuf = writer
                .DetachBuffer()
                .map_err(|e| format!("DataWriter::DetachBuffer: {e}"))?;

            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &ibuf,
                BitmapPixelFormat::Bgra8,
                frame.width as i32,
                frame.height as i32,
            )
            .map_err(|e| format!("SoftwareBitmap::CreateCopyFromBuffer: {e}"))?;

            let engine = OcrEngine::TryCreateFromUserProfileLanguages()
                .or_else(|_| {
                    let lang = Language::CreateLanguage(&HSTRING::from("en-US"))?;
                    OcrEngine::TryCreateFromLanguage(&lang)
                })
                .map_err(|e| format!("OcrEngine creation failed: {e}"))?;

            let ocr_res = engine
                .RecognizeAsync(&bitmap)
                .map_err(|e| format!("OcrEngine::RecognizeAsync: {e}"))?
                .get()
                .map_err(|e| format!("OcrEngine::RecognizeAsync::get: {e}"))?;

            let lines = ocr_res
                .Lines()
                .map_err(|e| format!("OcrResult::Lines: {e}"))?;
            let mut out_lines = Vec::new();
            for line in lines {
                if let Ok(txt) = line.Text() {
                    let s = txt.to_string_lossy();
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        out_lines.push(trimmed.to_string());
                    }
                }
            }
            if out_lines.is_empty() {
                if let Ok(full) = ocr_res.Text() {
                    return Ok(full.to_string_lossy().trim().to_string());
                }
            }
            Ok(out_lines.join("\n"))
        })();

        if com_inited {
            // SAFETY: Balances the matching `CoInitializeEx` call on this thread.
            unsafe {
                CoUninitialize();
            }
        }

        result.map_err(|detail| Win11Error::CommandFailed {
            program: "Windows.Media.Ocr".to_string(),
            detail,
        })
    }

    #[cfg(not(windows))]
    {
        Ok(String::new())
    }
}

/// Saves a timestamped screenshot PNG into `screenshots_dir` and copies it to the Windows clipboard.
pub fn save_screenshot_and_copy(
    frame: &CapturedFrameRgba,
    screenshots_dir: &Path,
) -> Result<(PathBuf, bool), Win11Error> {
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let out_path = screenshots_dir.join(format!("halcyon-shot-{stamp}.png"));
    frame.save_png(&out_path)?;
    let copied = copy_rgba_to_clipboard(frame);
    Ok((out_path, copied))
}

/// Saves region PNG, copies to clipboard for immediate `Ctrl+V` paste, and opens Google Lens.
pub fn launch_visual_lens_with_capture(
    frame: &CapturedFrameRgba,
    screenshots_dir: &Path,
) -> Result<PathBuf, Win11Error> {
    let (saved, _copied) = save_screenshot_and_copy(frame, screenshots_dir)?;
    let _ = launch_shell_target("https://lens.google.com/");
    Ok(saved)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn crops_samples_builds_loupe_and_packs_valid_cf_dib() {
        let mut rgba = vec![0u8; 8 * 8 * 4];
        for y in 0..8u32 {
            for x in 0..8u32 {
                let idx = ((y * 8 + x) * 4) as usize;
                rgba[idx] = (x * 30) as u8;
                rgba[idx + 1] = (y * 30) as u8;
                rgba[idx + 2] = 180;
                rgba[idx + 3] = 255;
            }
        }
        let frame = CapturedFrameRgba {
            width: 8,
            height: 8,
            origin_x: 100,
            origin_y: 50,
            rgba,
        };
        let px = frame.sample_rgba(3, 2);
        assert_eq!(px, Rgba8::rgba(90, 60, 180, 255));

        let crop = frame.crop_region(2, 2, 4, 3).unwrap();
        assert_eq!((crop.width, crop.height), (4, 3));
        assert_eq!((crop.origin_x, crop.origin_y), (102, 52));
        assert_eq!(crop.sample_rgba(1, 0), Rgba8::rgba(90, 60, 180, 255));

        let loupe = frame.build_magnifier_loupe(3, 2, 4, 6, [255, 255, 255]);
        assert_eq!((loupe.width, loupe.height), (54, 54));

        let dib = pack_cf_dib_bytes(&crop);
        assert_eq!(dib.len(), 40 + 4 * 3 * 4);
        assert_eq!(u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]), 40);
    }
}
