// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Soft wrap.
//!
//! The map is the single authority for turning a logical cursor position into
//! a screen row and column, and back again for clicks and vertical movement.

use crate::doc::buffer::Buffer;
use crate::doc::cursor::Cursor;
use crate::doc::text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// First character of the row within its line.
    pub start: usize,
    /// One past the last character of the row.
    pub end: usize,
}

pub struct WrapMap {
    width: usize,
    buffer_id: u64,
    version: u64,
    tab_width: usize,
    rows: Vec<Vec<Row>>,
    row_starts: Vec<usize>,
    total: usize,
}

impl WrapMap {
    pub fn build(buffer: &Buffer, width: usize, tab_width: usize) -> Self {
        let width = width.max(1);
        let tab_width = tab_width.max(1);
        let mut rows = Vec::with_capacity(buffer.line_count());
        let mut row_starts = Vec::with_capacity(buffer.line_count() + 1);
        let mut total = 0;

        for line in 0..buffer.line_count() {
            row_starts.push(total);
            let line_rows = wrap_line(&buffer.line_str(line), width, tab_width);
            total += line_rows.len();
            rows.push(line_rows);
        }
        row_starts.push(total);

        Self {
            width,
            buffer_id: buffer.id(),
            version: buffer.version(),
            tab_width,
            rows,
            row_starts,
            total,
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn buffer_id(&self) -> u64 {
        self.buffer_id
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn total_rows(&self) -> usize {
        self.total
    }

    pub fn line_count(&self) -> usize {
        self.rows.len()
    }

    pub fn rows_for_line(&self, line: usize) -> &[Row] {
        &self.rows[line.min(self.rows.len().saturating_sub(1))]
    }

    /// Absolute visual row where a line starts.
    pub fn row_start(&self, line: usize) -> usize {
        self.row_starts[line.min(self.rows.len())]
    }

    /// Visual row to `(line, row within the line)`.
    pub fn line_of_row(&self, row: usize) -> (usize, usize) {
        let row = row.min(self.total.saturating_sub(1));
        let line = self
            .row_starts
            .partition_point(|start| *start <= row)
            .saturating_sub(1);
        (line, row - self.row_starts[line])
    }

    /// Where the cursor sits on screen, as `(absolute row, visual column)`.
    pub fn cursor_at(&self, buffer: &Buffer, cursor: Cursor) -> (usize, usize) {
        let line = cursor.line.min(self.rows.len().saturating_sub(1));
        let rows = &self.rows[line];
        let col = cursor.col.min(buffer.line_char_len(line));
        let index = rows
            .iter()
            .position(|row| col < row.end)
            .unwrap_or(rows.len().saturating_sub(1));
        let row = rows[index];
        let text = buffer.line_str(line);
        let slice = text::slice_chars(&text, row.start, col);
        let visual = text::width(&slice, self.tab_width);
        (self.row_starts[line] + index, visual)
    }

    /// Screen position to a logical position.
    pub fn pos_at(&self, buffer: &Buffer, row: usize, visual_col: usize) -> (usize, usize) {
        let (line, index) = self.line_of_row(row);
        let span = self.rows[line][index];
        let text = buffer.line_str(line);
        let chars: Vec<char> = text.chars().collect();
        let mut width = 0;
        let mut col = span.start;

        for (i, ch) in chars
            .iter()
            .enumerate()
            .skip(span.start)
            .take(span.end.min(chars.len()).saturating_sub(span.start))
        {
            if width >= visual_col {
                col = i;
                break;
            }
            let cell = text::char_width(*ch, width, self.tab_width);
            if width + cell > visual_col {
                col = i;
                break;
            }
            width += cell;
            col = i + 1;
        }

        (line, col.min(chars.len()))
    }

    /// The text of one visual row, with tabs expanded.
    pub fn row_text(&self, buffer: &Buffer, line: usize, index: usize) -> String {
        let span = self.rows[line][index];
        let text = buffer.line_str(line);
        text::expand_tabs(
            &text::slice_chars(&text, span.start, span.end),
            self.tab_width,
        )
    }

    /// Display width of one visual row.
    pub fn row_width(&self, buffer: &Buffer, line: usize, index: usize) -> usize {
        text::width(&self.row_text(buffer, line, index), self.tab_width)
    }
}

fn wrap_line(text: &str, width: usize, tab_width: usize) -> Vec<Row> {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len == 0 {
        return vec![Row { start: 0, end: 0 }];
    }

    let mut rows = Vec::new();
    let mut start = 0;
    while start < len {
        let mut cells = 0;
        let mut end = start;
        while end < len {
            let cell = text::char_width(chars[end], cells, tab_width);
            if cells + cell > width {
                break;
            }
            cells += cell;
            end += 1;
        }
        if end == start {
            // A single character wider than the panel still needs a row.
            end = start + 1;
        }
        if end < len {
            let mut brk = end;
            for j in (start..end).rev() {
                if chars[j].is_whitespace() {
                    // Ignore a break point that would waste most of the row,
                    // which happens in the middle of a long word.
                    if j > start && j + 1 - start >= width / 2 {
                        brk = j + 1;
                    }
                    break;
                }
            }
            end = brk;
        }
        rows.push(Row { start, end });
        start = end;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lines_take_one_row() {
        let rows = wrap_line("hello", 20, 4);
        assert_eq!(rows, vec![Row { start: 0, end: 5 }]);
    }

    #[test]
    fn empty_lines_take_one_empty_row() {
        let rows = wrap_line("", 20, 4);
        assert_eq!(rows, vec![Row { start: 0, end: 0 }]);
    }

    #[test]
    fn wrapping_prefers_a_space() {
        let rows = wrap_line("alpha beta gamma", 10, 4);
        assert_eq!(rows[0], Row { start: 0, end: 6 });
        assert_eq!(rows[1], Row { start: 6, end: 16 });
    }

    #[test]
    fn long_words_break_hard() {
        let rows = wrap_line("aaaaaaaaaaaa", 5, 4);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], Row { start: 0, end: 5 });
    }

    #[test]
    fn wide_characters_do_not_split() {
        let rows = wrap_line("日本語", 4, 4);
        assert_eq!(rows[0], Row { start: 0, end: 2 });
        assert_eq!(rows[1], Row { start: 2, end: 3 });
    }

    #[test]
    fn cursor_maps_to_rows_and_back() {
        let buffer = Buffer::from_text("alpha beta gamma");
        let wrap = WrapMap::build(&buffer, 10, 4);
        let cursor = Cursor { line: 0, col: 8 };
        let (row, col) = wrap.cursor_at(&buffer, cursor);
        assert_eq!(row, 1);
        assert_eq!(col, 2);
        let (line, back) = wrap.pos_at(&buffer, row, col);
        assert_eq!((line, back), (0, 8));
    }

    #[test]
    fn cursor_round_trips_across_a_multiline_buffer() {
        let buffer = Buffer::from_text("one two three four\nfive\nsix seven");
        let wrap = WrapMap::build(&buffer, 8, 4);
        for line in 0..buffer.line_count() {
            for col in 0..=buffer.line_char_len(line) {
                let (row, visual) = wrap.cursor_at(&buffer, Cursor { line, col });
                let (back_line, back_col) = wrap.pos_at(&buffer, row, visual);
                assert_eq!(
                    (back_line, back_col),
                    (line, col),
                    "round trip failed at {line}:{col}"
                );
            }
        }
    }

    #[test]
    fn visual_columns_account_for_wide_characters() {
        let buffer = Buffer::from_text("日本語です");
        let wrap = WrapMap::build(&buffer, 20, 4);
        let (_, col) = wrap.cursor_at(&buffer, Cursor { line: 0, col: 2 });
        assert_eq!(col, 4);
    }
}
