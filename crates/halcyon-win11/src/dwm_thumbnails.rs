//! Zero-copy Windows 11 DWM Live Window Thumbnail manager (`DwmRegisterThumbnail`) for `Win+Tab` Overview.

use std::collections::{BTreeMap, BTreeSet};

use crate::workarea::PixelRect;

/// Target rectangle & opacity for a live DWM window thumbnail inside the Overview grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DwmThumbnailSlot {
    pub source_hwnd: usize,
    pub dest_rect: PixelRect,
    pub opacity: u8,
}

/// Manages zero-copy DWM live thumbnails bound to Halcyon's `OverlayWindow`.
/// Automatically unregisters all handles when Overview closes or on `Drop`.
pub struct DwmThumbnailManager {
    dest_hwnd: usize,
    /// Maps `source_hwnd -> hthumbnailid: isize` (exact `windows-sys 0.59` handle type).
    registered: BTreeMap<usize, isize>,
}

impl DwmThumbnailManager {
    /// Creates a thumbnail manager targeting `dest_hwnd` (Halcyon's overlay window).
    #[must_use]
    pub const fn new(dest_hwnd: usize) -> Self {
        Self {
            dest_hwnd,
            registered: BTreeMap::new(),
        }
    }

    /// Number of currently registered live DWM thumbnails.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.registered.len()
    }

    /// Synchronizes live DWM thumbnails with the Overview UI's computed card destination slots.
    /// Immediately releases all thumbnails when `active == false` or `slots` is empty.
    pub fn sync_slots(&mut self, active: bool, slots: &[DwmThumbnailSlot]) {
        if !active || slots.is_empty() || self.dest_hwnd == 0 {
            self.clear_all();
            return;
        }

        let desired: BTreeSet<usize> = slots.iter().map(|s| s.source_hwnd).collect();
        let stale: Vec<usize> = self
            .registered
            .keys()
            .copied()
            .filter(|h| !desired.contains(h))
            .collect();
        for hwnd in stale {
            if let Some(thumb) = self.registered.remove(&hwnd) {
                unregister_thumb_impl(thumb);
            }
        }

        for slot in slots {
            if slot.source_hwnd == 0 || slot.source_hwnd == self.dest_hwnd {
                continue;
            }
            let thumb_id = if let Some(&existing) = self.registered.get(&slot.source_hwnd) {
                existing
            } else if let Some(created) = register_thumb_impl(self.dest_hwnd, slot.source_hwnd) {
                self.registered.insert(slot.source_hwnd, created);
                created
            } else {
                continue;
            };
            update_thumb_impl(thumb_id, slot.dest_rect, slot.opacity);
        }
    }

    /// Unregisters every live DWM thumbnail immediately.
    pub fn clear_all(&mut self) {
        let handles: Vec<isize> = self.registered.values().copied().collect();
        self.registered.clear();
        for h in handles {
            unregister_thumb_impl(h);
        }
    }
}

impl Drop for DwmThumbnailManager {
    fn drop(&mut self) {
        self.clear_all();
    }
}

/// Computes an aspect-preserving letterboxed rectangle inside `dest` for a `(src_w, src_h)` window.
#[must_use]
pub fn fit_thumbnail_rect(dest: PixelRect, src_w: i32, src_h: i32) -> PixelRect {
    let dw = dest.width().max(1);
    let dh = dest.height().max(1);
    if src_w <= 0 || src_h <= 0 {
        return dest;
    }
    let scale = (dw as f32 / src_w as f32).min(dh as f32 / src_h as f32);
    let fit_w = ((src_w as f32 * scale).round() as i32).clamp(1, dw);
    let fit_h = ((src_h as f32 * scale).round() as i32).clamp(1, dh);
    let x0 = dest.left + (dw - fit_w) / 2;
    let y0 = dest.top + (dh - fit_h) / 2;
    PixelRect::new(x0, y0, x0 + fit_w, y0 + fit_h)
}

#[cfg(windows)]
fn register_thumb_impl(dest_hwnd: usize, source_hwnd: usize) -> Option<isize> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::DwmRegisterThumbnail;

    let mut thumb_id: isize = 0;
    // SAFETY: `DwmRegisterThumbnail` writes an opaque `isize` handle into `thumb_id` for valid HWNDs.
    let hr = unsafe { DwmRegisterThumbnail(dest_hwnd as HWND, source_hwnd as HWND, &mut thumb_id) };
    if hr == 0 && thumb_id != 0 {
        Some(thumb_id)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn register_thumb_impl(_dest_hwnd: usize, _source_hwnd: usize) -> Option<isize> {
    None
}

#[cfg(windows)]
fn update_thumb_impl(thumb_id: isize, dest_rect: PixelRect, opacity: u8) {
    use windows_sys::Win32::Foundation::{RECT, SIZE};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmQueryThumbnailSourceSize, DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES,
        DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    };

    let mut src_size = SIZE { cx: 0, cy: 0 };
    // SAFETY: `DwmQueryThumbnailSourceSize` writes source pixel dimensions for a live `thumb_id`.
    let fitted = unsafe {
        if DwmQueryThumbnailSourceSize(thumb_id, &mut src_size) == 0 {
            fit_thumbnail_rect(dest_rect, src_size.cx, src_size.cy)
        } else {
            dest_rect
        }
    };

    // Constructed strictly by value (`DWM_THUMBNAIL_PROPERTIES` is `#[repr(C, packed(1))]`).
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION
            | DWM_TNP_VISIBLE
            | DWM_TNP_OPACITY
            | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT {
            left: fitted.left,
            top: fitted.top,
            right: fitted.right,
            bottom: fitted.bottom,
        },
        rcSource: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        opacity,
        fVisible: 1,
        fSourceClientAreaOnly: 0,
    };
    // SAFETY: Passes aligned pointer to by-value `DWM_THUMBNAIL_PROPERTIES` for valid `thumb_id`.
    unsafe {
        let _ = DwmUpdateThumbnailProperties(thumb_id, &props);
    }
}

#[cfg(not(windows))]
fn update_thumb_impl(_thumb_id: isize, _dest_rect: PixelRect, _opacity: u8) {}

#[cfg(windows)]
fn unregister_thumb_impl(thumb_id: isize) {
    use windows_sys::Win32::Graphics::Dwm::DwmUnregisterThumbnail;
    // SAFETY: Unregisters a live DWM thumbnail handle previously obtained from `DwmRegisterThumbnail`.
    unsafe {
        let _ = DwmUnregisterThumbnail(thumb_id);
    }
}

#[cfg(not(windows))]
fn unregister_thumb_impl(_thumb_id: isize) {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn letterboxes_wide_window_inside_square_slot_without_stretching() {
        let dest = PixelRect::new(100, 100, 300, 300); // 200x200
        let fitted = fit_thumbnail_rect(dest, 1920, 1080);
        assert_eq!(fitted.width(), 200);
        assert_eq!(fitted.height(), 113);
        assert_eq!(fitted.left, 100);
        assert!(fitted.top > 100 && fitted.bottom < 300);
    }
}
