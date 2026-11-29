// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Logical cursor position: a line and a character column within it.
//! Vertical movement lives with the view, because soft wrap decides which row
//! sits above which.

use crate::doc::buffer::Buffer;
use crate::doc::text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub line: usize,
    pub col: usize,
}

impl Default for Cursor {
    fn default() -> Self {
        Self::new()
    }
}

impl Cursor {
    pub fn new() -> Self {
        Self { line: 0, col: 0 }
    }

    pub fn char_index(&self, buffer: &Buffer) -> usize {
        buffer.char_index(self.line, self.col)
    }

    pub fn clamp(&mut self, buffer: &Buffer) {
        self.line = self.line.min(buffer.line_count().saturating_sub(1));
        self.col = self.col.min(buffer.line_char_len(self.line));
    }

    pub fn move_left(&mut self, buffer: &Buffer) {
        if self.col > 0 {
            let line = buffer.line_str(self.line);
            self.col = text::prev_grapheme(&line, self.col);
        } else if self.line > 0 {
            self.line -= 1;
            self.col = buffer.line_char_len(self.line);
        }
    }

    pub fn move_right(&mut self, buffer: &Buffer) {
        let len = buffer.line_char_len(self.line);
        if self.col < len {
            let line = buffer.line_str(self.line);
            self.col = text::next_grapheme(&line, self.col);
        } else if self.line + 1 < buffer.line_count() {
            self.line += 1;
            self.col = 0;
        }
    }

    pub fn move_home(&mut self) {
        self.col = 0;
    }

    pub fn move_end(&mut self, buffer: &Buffer) {
        self.col = buffer.line_char_len(self.line);
    }

    pub fn move_to_start(&mut self) {
        self.line = 0;
        self.col = 0;
    }

    pub fn move_to_end(&mut self, buffer: &Buffer) {
        self.line = buffer.line_count().saturating_sub(1);
        self.col = buffer.line_char_len(self.line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor_at(line: usize, col: usize) -> Cursor {
        Cursor { line, col }
    }

    #[test]
    fn left_moves_over_a_grapheme() {
        let buffer = Buffer::from_text("e\u{301}x");
        let mut cursor = cursor_at(0, 2);
        cursor.move_left(&buffer);
        assert_eq!(cursor, cursor_at(0, 0));
        cursor.move_right(&buffer);
        assert_eq!(cursor, cursor_at(0, 2));
    }

    #[test]
    fn left_at_line_start_wraps_to_the_previous_line() {
        let buffer = Buffer::from_text("one\ntwo");
        let mut cursor = cursor_at(1, 0);
        cursor.move_left(&buffer);
        assert_eq!(cursor, cursor_at(0, 3));
    }

    #[test]
    fn right_at_line_end_wraps_to_the_next_line() {
        let buffer = Buffer::from_text("one\ntwo");
        let mut cursor = cursor_at(0, 3);
        cursor.move_right(&buffer);
        assert_eq!(cursor, cursor_at(1, 0));
    }

    #[test]
    fn right_at_document_end_stays_put() {
        let buffer = Buffer::from_text("one");
        let mut cursor = cursor_at(0, 3);
        for _ in 0..5 {
            cursor.move_right(&buffer);
        }
        assert_eq!(cursor, cursor_at(0, 3));
    }

    #[test]
    fn arabic_columns_are_character_columns() {
        let buffer = Buffer::from_text("سلام");
        let mut cursor = cursor_at(0, 0);
        cursor.move_right(&buffer);
        assert_eq!(cursor.col, 1);
        cursor.move_end(&buffer);
        assert_eq!(cursor.col, 4);
        cursor.move_home();
        assert_eq!(cursor.col, 0);
    }

    #[test]
    fn clamp_keeps_the_cursor_inside_the_buffer() {
        let buffer = Buffer::from_text("abc\ndef");
        let mut cursor = cursor_at(9, 9);
        cursor.clamp(&buffer);
        assert_eq!(cursor, cursor_at(1, 3));
    }
}
