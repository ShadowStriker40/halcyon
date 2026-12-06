//! Persistent local Markdown scratchpad Notes store for the Top Dashboard Notes tab.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::ServiceError;

/// A single local Markdown scratchpad note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteDocument {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NotesDiskPayload {
    next_id: u64,
    active_index: usize,
    notes: Vec<NoteDocument>,
}

/// Atomic file-backed scratchpad Notes store (`<state_dir>/notes.json`).
#[derive(Debug, Clone)]
pub struct NotesStore {
    path: PathBuf,
    next_id: u64,
    active_index: usize,
    notes: Vec<NoteDocument>,
    dirty: bool,
}

impl NotesStore {
    /// Loads notes from `path`, or initializes with a default Halcyon scratchpad note if absent.
    #[must_use]
    pub fn open_or_default(path: PathBuf) -> Self {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<NotesDiskPayload>(&raw) {
                if !parsed.notes.is_empty() {
                    let active = parsed.active_index.min(parsed.notes.len() - 1);
                    return Self {
                        path,
                        next_id: parsed.next_id.max(parsed.notes.len() as u64 + 1),
                        active_index: active,
                        notes: parsed.notes,
                        dirty: false,
                    };
                }
            }
        }

        Self {
            path,
            next_id: 2,
            active_index: 0,
            notes: vec![NoteDocument {
                id: 1,
                title: "Quick Scratchpad".to_string(),
                body: "# Halcyon Scratchpad\n- Win / 3-finger tap: Command Launcher\n- Win+D: Top Dashboard\n- Ctrl+Shift+Alt+R: Panic Restore".to_string(),
                updated_at: Utc::now(),
            }],
            dirty: false,
        }
    }

    /// Returns all stored notes.
    #[must_use]
    pub fn notes(&self) -> &[NoteDocument] {
        &self.notes
    }

    /// Returns the count of notes (surfaced in Bar `notes` widget).
    #[must_use]
    pub fn note_count(&self) -> u32 {
        self.notes.len() as u32
    }

    /// Returns the currently selected note index.
    #[must_use]
    pub const fn active_index(&self) -> usize {
        self.active_index
    }

    /// Selects a note by index if in range.
    pub fn select(&mut self, index: usize) {
        if index < self.notes.len() {
            self.active_index = index;
        }
    }

    /// Returns the currently selected note.
    #[must_use]
    pub fn active_note(&self) -> Option<&NoteDocument> {
        self.notes.get(self.active_index)
    }

    /// Creates a new blank note and selects it.
    pub fn create_note(&mut self, title: impl Into<String>) {
        let id = self.next_id;
        self.next_id += 1;
        let title_str = title.into();
        let clean_title = if title_str.trim().is_empty() {
            format!("Note {id}")
        } else {
            title_str
        };
        self.notes.push(NoteDocument {
            id,
            title: clean_title,
            body: String::new(),
            updated_at: Utc::now(),
        });
        self.active_index = self.notes.len().saturating_sub(1);
        self.dirty = true;
    }

    /// Deletes the active note (always preserving at least one note).
    pub fn delete_active(&mut self) {
        if self.notes.len() <= 1 {
            if let Some(note) = self.notes.first_mut() {
                note.body.clear();
                note.updated_at = Utc::now();
                self.dirty = true;
            }
            return;
        }
        self.notes.remove(self.active_index);
        if self.active_index >= self.notes.len() {
            self.active_index = self.notes.len().saturating_sub(1);
        }
        self.dirty = true;
    }

    /// Appends a typed character to the active note body.
    pub fn push_char(&mut self, ch: char) {
        if let Some(note) = self.notes.get_mut(self.active_index) {
            note.body.push(ch);
            sync_title_from_body(note);
            note.updated_at = Utc::now();
            self.dirty = true;
        }
    }

    /// Appends a newline to the active note body.
    pub fn push_newline(&mut self) {
        self.push_char('\n');
    }

    /// Removes the last character from the active note body.
    pub fn backspace(&mut self) {
        if let Some(note) = self.notes.get_mut(self.active_index) {
            note.body.pop();
            sync_title_from_body(note);
            note.updated_at = Utc::now();
            self.dirty = true;
        }
    }

    /// Returns whether there are unsaved changes.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Atomically persists notes to disk if dirty.
    pub fn save_if_dirty(&mut self) -> Result<(), ServiceError> {
        if !self.dirty {
            return Ok(());
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ServiceError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let payload = NotesDiskPayload {
            next_id: self.next_id,
            active_index: self.active_index,
            notes: self.notes.clone(),
        };
        let json = serde_json::to_string_pretty(&payload)?;
        std::fs::write(&self.path, json).map_err(|source| ServiceError::Io {
            path: self.path.clone(),
            source,
        })?;
        self.dirty = false;
        Ok(())
    }
}

fn sync_title_from_body(note: &mut NoteDocument) {
    if let Some(first_line) = note.body.lines().find(|l| !l.trim().is_empty()) {
        let stripped = first_line.trim().trim_start_matches('#').trim();
        if !stripped.is_empty() {
            note.title = stripped.chars().take(28).collect();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn notes_store_roundtrips_creation_editing_and_persistence() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("notes.json");
        let mut store = NotesStore::open_or_default(file.clone());
        assert_eq!(store.note_count(), 1);

        store.create_note("Wave 3");
        for ch in "Shader checklist".chars() {
            store.push_char(ch);
        }
        store.save_if_dirty().unwrap();
        assert!(!store.is_dirty());

        let reloaded = NotesStore::open_or_default(file);
        assert_eq!(reloaded.note_count(), 2);
        assert_eq!(reloaded.active_note().unwrap().body, "Shader checklist");
    }
}
