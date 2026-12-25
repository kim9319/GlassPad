use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::encoding::{LineEnding, TextEncoding};

/// Lightweight document tab state. For the currently active tab, the authoritative
/// text lives inside Win32 RichEdit (zero duplicate buffer in Rust heap RAM).
#[derive(Debug, Clone)]
pub struct DocumentTab {
    pub untitled_number: Option<usize>,
    pub path: Option<PathBuf>,
    /// Populated only while this tab is inactive. Cleared when loaded into RichEdit.
    pub inactive_text: String,
    pub is_dirty: bool,
    saved_hash: u64,
    saved_len: usize,
    pub saved_encoding: TextEncoding,
    pub saved_line_ending: LineEnding,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub cursor_char: usize,
    pub disk_mtime: Option<SystemTime>,
    pub disk_len: Option<u64>,
    pub external_change_pending: bool,
}

fn read_file_stamp(path: &Path) -> (Option<SystemTime>, Option<u64>) {
    match std::fs::metadata(path) {
        Ok(meta) => (meta.modified().ok(), Some(meta.len())),
        Err(_) => (None, None),
    }
}

pub fn hash_content(s: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}

impl DocumentTab {
    pub fn new_untitled(untitled_number: usize) -> Self {
        Self {
            untitled_number: Some(untitled_number),
            path: None,
            inactive_text: String::new(),
            is_dirty: false,
            saved_hash: hash_content(""),
            saved_len: 0,
            saved_encoding: TextEncoding::Utf8,
            saved_line_ending: LineEnding::CrLf,
            encoding: TextEncoding::Utf8,
            line_ending: LineEnding::CrLf,
            cursor_char: 0,
            disk_mtime: None,
            disk_len: None,
            external_change_pending: false,
        }
    }

    pub fn from_file(
        path: PathBuf,
        content: String,
        encoding: TextEncoding,
        line_ending: LineEnding,
    ) -> Self {
        let saved_hash = hash_content(&content);
        let saved_len = content.len();
        let (disk_mtime, disk_len) = read_file_stamp(&path);
        Self {
            untitled_number: None,
            path: Some(path),
            inactive_text: content,
            is_dirty: false,
            saved_hash,
            saved_len,
            saved_encoding: encoding,
            saved_line_ending: line_ending,
            encoding,
            line_ending,
            cursor_char: 0,
            disk_mtime,
            disk_len,
            external_change_pending: false,
        }
    }

    pub fn from_restored_draft(
        path: Option<PathBuf>,
        untitled_number: Option<usize>,
        content: String,
        encoding: TextEncoding,
        line_ending: LineEnding,
        cursor_char: usize,
        mark_dirty: bool,
    ) -> Self {
        let saved_hash = if mark_dirty {
            hash_content(&content).wrapping_add(1)
        } else {
            hash_content(&content)
        };
        let saved_len = if mark_dirty {
            content.len().wrapping_add(1)
        } else {
            content.len()
        };
        let (disk_mtime, disk_len) = path
            .as_deref()
            .map(read_file_stamp)
            .unwrap_or((None, None));
        Self {
            untitled_number,
            path,
            inactive_text: content,
            is_dirty: mark_dirty,
            saved_hash,
            saved_len,
            saved_encoding: encoding,
            saved_line_ending: line_ending,
            encoding,
            line_ending,
            cursor_char,
            disk_mtime,
            disk_len,
            external_change_pending: false,
        }
    }

    pub fn refresh_disk_stamp(&mut self) {
        if let Some(p) = self.path.as_deref() {
            let (mtime, len) = read_file_stamp(p);
            self.disk_mtime = mtime;
            self.disk_len = len;
        }
        self.external_change_pending = false;
    }

    /// Returns `true` if the backing file on disk changed since last load/save/ignore.
    pub fn check_external_change(&mut self) -> bool {
        let Some(p) = self.path.as_deref() else {
            return false;
        };
        let (mtime, len) = read_file_stamp(p);
        if mtime.is_none() && len.is_none() {
            return false;
        }
        if mtime != self.disk_mtime || len != self.disk_len {
            self.external_change_pending = true;
            return true;
        }
        false
    }

    pub fn title(&self) -> String {
        if let Some(path) = &self.path {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned())
        } else {
            format!("Untitled {}", self.untitled_number.unwrap_or(1))
        }
    }

    pub fn update_dirty_from_text(&mut self, text: &str) {
        let text_changed = text.len() != self.saved_len || hash_content(text) != self.saved_hash;
        let meta_changed = self.path.is_some()
            && (self.encoding != self.saved_encoding || self.line_ending != self.saved_line_ending);
        self.is_dirty = text_changed || meta_changed;
    }

    pub fn mark_saved(&mut self, path: PathBuf, text: &str) {
        self.path = Some(path);
        self.untitled_number = None;
        self.saved_hash = hash_content(text);
        self.saved_len = text.len();
        self.saved_encoding = self.encoding;
        self.saved_line_ending = self.line_ending;
        self.is_dirty = false;
        self.refresh_disk_stamp();
    }

    pub fn mark_saved_in_place(&mut self, text: &str) {
        self.saved_hash = hash_content(text);
        self.saved_len = text.len();
        self.saved_encoding = self.encoding;
        self.saved_line_ending = self.line_ending;
        self.is_dirty = false;
        self.refresh_disk_stamp();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_tracking_tracks_text_and_metadata() {
        let mut tab = DocumentTab::new_untitled(1);
        assert!(!tab.is_dirty);

        tab.update_dirty_from_text("hello");
        assert!(tab.is_dirty);

        tab.update_dirty_from_text("");
        assert!(!tab.is_dirty);

        tab.mark_saved(PathBuf::from("test.txt"), "abc");
        assert!(!tab.is_dirty);

        tab.encoding = TextEncoding::Utf8Bom;
        tab.update_dirty_from_text("abc");
        assert!(tab.is_dirty);
    }
}
