// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! A rope-backed buffer with a character-indexed public API.
//!
//! Byte offsets stay inside this module. Callers work in lines and character
//! columns, which is what the cursor, the wrap map and the renderer need.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ropey::{LineType, Rope};

const LT: LineType = LineType::LF_CR;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct Buffer {
    id: u64,
    rope: Rope,
    path: Option<PathBuf>,
    name: Option<String>,
    modified: bool,
    version: u64,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    pub fn new() -> Self {
        Self::from_text("")
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            rope: Rope::from_str(text),
            path: None,
            name: None,
            modified: false,
            version: 0,
        }
    }

    pub fn load<P: AsRef<Path>>(path: P) -> color_eyre::Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)?;
        let rope = Rope::from_str(&text);
        Ok(Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            rope,
            path: Some(path.to_path_buf()),
            name: None,
            modified: false,
            version: 0,
        })
    }

    pub fn save<P: AsRef<Path>>(&self, path: P) -> color_eyre::Result<()> {
        crate::fs::save::atomic_write(path.as_ref(), self.rope.to_string().as_bytes())?;
        Ok(())
    }

    /// Write back to the buffer's own path and clear the modified flag.
    pub fn save_in_place(&mut self) -> color_eyre::Result<()> {
        let path = self.path.clone();
        match path {
            Some(path) => {
                self.save(&path)?;
                self.modified = false;
                Ok(())
            }
            None => Err(color_eyre::eyre::eyre!("buffer has no path")),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Unique per buffer instance. Caches use it to notice a replacement even
    /// when the version and the text length happen to match.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn set_path(&mut self, path: Option<PathBuf>) {
        self.path = path;
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .map_or_else(
                || self.name.clone().unwrap_or_else(|| "untitled".to_string()),
                ToString::to_string,
            )
    }

    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name;
    }

    pub fn modified(&self) -> bool {
        self.modified
    }

    pub fn set_modified(&mut self, modified: bool) {
        self.modified = modified;
    }

    /// Bumped on every edit. Caches compare it instead of hashing the text.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines(LT)
    }

    /// Starting character index of a line.
    pub fn line_start_char(&self, line: usize) -> usize {
        let line = line.min(self.line_count());
        let byte = self.rope.line_to_byte_idx(line, LT);
        self.rope.byte_to_char_idx(byte)
    }

    /// The line without its break, as a string.
    pub fn line_str(&self, line: usize) -> String {
        if line >= self.line_count() {
            return String::new();
        }
        let mut text = self.rope.line(line, LT).to_string();
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        text
    }

    /// Number of characters in a line, excluding its break.
    pub fn line_char_len(&self, line: usize) -> usize {
        self.line_str(line).chars().count()
    }

    /// Character index of a line and column.
    pub fn char_index(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.line_count().saturating_sub(1));
        self.line_start_char(line) + col.min(self.line_char_len(line))
    }

    pub fn line_of_char(&self, char_idx: usize) -> usize {
        let char_idx = char_idx.min(self.len_chars());
        let byte = self.rope.char_to_byte_idx(char_idx);
        self.rope.byte_to_line_idx(byte, LT)
    }

    pub fn col_of_char(&self, char_idx: usize) -> usize {
        char_idx - self.line_start_char(self.line_of_char(char_idx))
    }

    pub fn char_at(&self, char_idx: usize) -> Option<char> {
        if char_idx >= self.len_chars() {
            return None;
        }
        let byte = self.rope.char_to_byte_idx(char_idx);
        Some(self.rope.char(byte))
    }

    /// Text between two character indices.
    pub fn text_range(&self, start: usize, end: usize) -> String {
        let start = start.min(self.len_chars());
        let end = end.min(self.len_chars()).max(start);
        let start_byte = self.rope.char_to_byte_idx(start);
        let end_byte = self.rope.char_to_byte_idx(end);
        self.rope.slice(start_byte..end_byte).to_string()
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn insert(&mut self, char_idx: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let char_idx = char_idx.min(self.len_chars());
        let byte = self.rope.char_to_byte_idx(char_idx);
        self.rope.insert(byte, text);
        self.version += 1;
        self.modified = true;
    }

    pub fn remove(&mut self, start: usize, end: usize) {
        let start = start.min(self.len_chars());
        let end = end.min(self.len_chars());
        if start >= end {
            return;
        }
        let start_byte = self.rope.char_to_byte_idx(start);
        let end_byte = self.rope.char_to_byte_idx(end);
        self.rope.remove(start_byte..end_byte);
        self.version += 1;
        self.modified = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_buffer_has_one_line() {
        let buffer = Buffer::new();
        assert_eq!(buffer.line_count(), 1);
        assert_eq!(buffer.len_chars(), 0);
        assert_eq!(buffer.line_str(0), "");
        assert!(!buffer.modified());
    }

    #[test]
    fn lines_exclude_their_break() {
        let buffer = Buffer::from_text("one\ntwo\nthree");
        assert_eq!(buffer.line_count(), 3);
        assert_eq!(buffer.line_str(0), "one");
        assert_eq!(buffer.line_char_len(0), 3);
        assert_eq!(buffer.line_str(2), "three");
        assert_eq!(buffer.line_start_char(1), 4);
    }

    #[test]
    fn arabic_text_is_char_indexed() {
        let mut buffer = Buffer::from_text("سلام");
        assert_eq!(buffer.len_chars(), 4);
        assert_eq!(buffer.line_char_len(0), 4);
        buffer.insert(2, "x");
        assert_eq!(buffer.text(), "سلxام");
        buffer.remove(2, 3);
        assert_eq!(buffer.text(), "سلام");
    }

    #[test]
    fn insert_and_remove_bump_the_version() {
        let mut buffer = Buffer::new();
        buffer.insert(0, "abc");
        assert_eq!(buffer.version(), 1);
        buffer.remove(1, 2);
        assert_eq!(buffer.version(), 2);
        assert!(buffer.modified());
    }

    #[test]
    fn text_range_is_char_based() {
        let buffer = Buffer::from_text("aسb");
        assert_eq!(buffer.text_range(1, 3), "سb");
        assert_eq!(buffer.text_range(2, 2), "");
    }

    #[test]
    fn load_and_save_round_trip() {
        let dir = std::env::temp_dir().join(format!("mut-buffer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("round.tex");
        std::fs::write(&path, "alpha\nbeta\n").unwrap();

        let mut buffer = Buffer::load(&path).unwrap();
        assert_eq!(buffer.line_count(), 3);
        assert_eq!(buffer.line_str(1), "beta");

        buffer.insert(buffer.len_chars(), "gamma");
        buffer.save(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "alpha\nbeta\ngamma"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        let dir = std::env::temp_dir().join(format!("mut-utf8-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.tex");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(Buffer::load(&path).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_in_place_clears_the_flag() {
        let dir = std::env::temp_dir().join(format!("mut-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save.tex");
        std::fs::write(&path, "x").unwrap();

        let mut buffer = Buffer::load(&path).unwrap();
        buffer.insert(0, "y");
        assert!(buffer.modified());
        buffer.save_in_place().unwrap();
        assert!(!buffer.modified());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "yx");

        std::fs::remove_dir_all(&dir).ok();
    }
}
