//! Live Windows 11 Unicode clipboard history manager (`WM_CLIPBOARDUPDATE` + `CF_UNICODETEXT`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Single entry inside Halcyon's deduplicated clipboard history ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub text: String,
    pub preview: String,
    pub char_count: usize,
    pub copied_at: DateTime<Utc>,
    pub pinned: bool,
}

/// In-memory deduplicated clipboard history ring buffer synced with Windows `CF_UNICODETEXT`.
#[derive(Debug, Clone)]
pub struct ClipboardHistoryManager {
    max_entries: usize,
    next_id: u64,
    entries: Vec<ClipboardEntry>,
}

impl ClipboardHistoryManager {
    /// Creates a new clipboard history manager capped at `max_entries`.
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.clamp(8, 250),
            next_id: 1,
            entries: Vec::new(),
        }
    }

    /// Reads the current Windows clipboard text and records it if non-empty and changed.
    pub fn capture_from_os(&mut self) -> bool {
        if let Some(text) = read_clipboard_text() {
            return self.record_text(text);
        }
        false
    }

    /// Inserts a text clip into history, deduplicating identical entries and honoring pins.
    pub fn record_text(&mut self, text: String) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        if let Some(existing_idx) = self.entries.iter().position(|e| e.text == text) {
            let mut item = self.entries.remove(existing_idx);
            item.copied_at = Utc::now();
            self.entries.insert(0, item);
            return existing_idx != 0;
        }

        let preview = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(&text)
            .trim()
            .chars()
            .take(84)
            .collect();
        let char_count = text.chars().count();
        let id = self.next_id;
        self.next_id += 1;

        self.entries.insert(
            0,
            ClipboardEntry {
                id,
                text,
                preview,
                char_count,
                copied_at: Utc::now(),
                pinned: false,
            },
        );

        while self.entries.len() > self.max_entries {
            if let Some(drop_idx) = self.entries.iter().rposition(|e| !e.pinned) {
                self.entries.remove(drop_idx);
            } else {
                self.entries.pop();
            }
        }
        true
    }

    /// Returns all entries ordered most-recent first.
    #[must_use]
    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    /// Toggles the pinned status of entry `id`.
    pub fn toggle_pin(&mut self, id: u64) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.pinned = !entry.pinned;
            return true;
        }
        false
    }

    /// Copies `text` to the Windows clipboard and records it at the top of history.
    pub fn copy_and_record(&mut self, text: &str) -> bool {
        let ok = write_clipboard_text(text);
        self.record_text(text.to_string());
        ok
    }
}

/// Reads UTF-16 text (`CF_UNICODETEXT`) from the Windows system clipboard safely.
#[must_use]
pub fn read_clipboard_text() -> Option<String> {
    #[cfg(windows)]
    {
        use std::ptr::null_mut;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

        const CF_UNICODETEXT: u32 = 13;

        // SAFETY: Opens clipboard, locks valid `CF_UNICODETEXT` handle, reads null-terminated UTF-16, unlocks & closes.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let result = (|| {
                let handle = GetClipboardData(CF_UNICODETEXT);
                if handle.is_null() {
                    return None;
                }
                let ptr = GlobalLock(handle) as *const u16;
                if ptr.is_null() {
                    return None;
                }
                let mut len = 0usize;
                while len < 65_536 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle);
                Some(text)
            })();
            CloseClipboard();
            result
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Writes UTF-16 text (`CF_UNICODETEXT`) to the Windows system clipboard safely.
pub fn write_clipboard_text(text: &str) -> bool {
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

        const CF_UNICODETEXT: u32 = 13;
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * 2;

        // SAFETY: Allocates moveable global memory, copies UTF-16 buffer, transfers ownership to clipboard on success.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return false;
            }
            let ok = (|| {
                if EmptyClipboard() == 0 {
                    return false;
                }
                let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
                if hmem.is_null() {
                    return false;
                }
                let dst = GlobalLock(hmem) as *mut u16;
                if dst.is_null() {
                    GlobalFree(hmem);
                    return false;
                }
                copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                GlobalUnlock(hmem);
                if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                    GlobalFree(hmem);
                    return false;
                }
                true
            })();
            CloseClipboard();
            ok
        }
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_history_deduplicates_and_respects_pin_limit() {
        let mut mgr = ClipboardHistoryManager::new(8);
        assert!(mgr.record_text("alpha".into()));
        let first_id = mgr.entries()[0].id;
        assert!(mgr.toggle_pin(first_id));

        for i in 0..10 {
            mgr.record_text(format!("clip-{i}"));
        }
        assert_eq!(mgr.entries().len(), 8);
        assert!(mgr.entries().iter().any(|e| e.text == "alpha" && e.pinned));

        // Re-recording an existing clip moves it to index 0.
        assert!(mgr.record_text("clip-5".into()));
        assert_eq!(mgr.entries()[0].text, "clip-5");
    }
}
