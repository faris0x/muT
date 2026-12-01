// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Soft wrap.
//!
//! The map is the single authority for turning a logical cursor position into
//! a screen row and column, and back again for clicks and vertical movement.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::doc::bidi;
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
    rows: Vec<Vec<Row>>,
    tab_width: usize,
    bidi: RefCell<HashMap<(usize, usize), Rc<bidi::VisualRow>>>,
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
            rows,
            tab_width,
            bidi: RefCell::new(HashMap::new()),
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
        let visual = self.visual_row(buffer, line, index);
        let cell = bidi::caret_cell(&visual, col);
        (self.row_starts[line] + index, cell)
    }

    /// Screen position to a logical position.
    pub fn pos_at(&self, buffer: &Buffer, row: usize, visual_col: usize) -> (usize, usize) {
        let (line, index) = self.line_of_row(row);
        let text = buffer.line_str(line);
        let visual = self.visual_row(buffer, line, index);
        let col = bidi::logical_at(&visual, visual_col);
        (line, col.min(text.chars().count()))
    }

    /// Bidi-ordered glyphs for one visual row, computed on first use and
    /// cached until the next wrap rebuild.
    pub fn visual_row(&self, buffer: &Buffer, line: usize, index: usize) -> Rc<bidi::VisualRow> {
        let line = line.min(self.rows.len().saturating_sub(1));
        let rows = &self.rows[line];
        let index = index.min(rows.len().saturating_sub(1));
        if let Some(cached) = self.bidi.borrow().get(&(line, index)) {
            return cached.clone();
        }
        let span = rows[index];
        let text = buffer.line_str(line);
        let base = bidi::base_direction(&text);
        let visual = Rc::new(bidi::visual_row(
            &text,
            span.start,
            span.end,
            base,
            self.tab_width,
        ));
        self.bidi.borrow_mut().insert((line, index), visual.clone());
        visual
    }

    /// The text of one visual row, with tabs expanded.
    pub fn row_text(&self, buffer: &Buffer, line: usize, index: usize) -> String {
        self.visual_row(buffer, line, index).text()
    }

    /// Display width of one visual row.
    pub fn row_width(&self, buffer: &Buffer, line: usize, index: usize) -> usize {
        self.visual_row(buffer, line, index).width
    }
}

fn wrap_line(text: &str, width: usize, tab_width: usize) -> Vec<Row> {
    let clusters = text::graphemes(text);
    if clusters.is_empty() {
        return vec![Row { start: 0, end: 0 }];
    }

    let mut rows = Vec::new();
    let mut start = 0;
    while start < clusters.len() {
        let mut cells = 0;
        let mut end = start;
        while end < clusters.len() {
            let cell = text::grapheme_cells(&clusters[end], cells, tab_width);
            if cells + cell > width {
                break;
            }
            cells += cell;
            end += 1;
        }
        if end == start {
            // A single cluster wider than the panel still needs a row.
            end = start + 1;
        }
        if end < clusters.len() {
            let mut brk = end;
            for j in (start..end).rev() {
                if clusters[j].space {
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
        rows.push(Row {
            start: clusters[start].start,
            end: clusters[end - 1].end,
        });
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
    fn arabic_carets_round_trip_inside_a_run() {
        let buffer = Buffer::from_text("مرحبا");
        let wrap = WrapMap::build(&buffer, 20, 4);
        for col in 1..=4 {
            let (row, cell) = wrap.cursor_at(&buffer, Cursor { line: 0, col });
            let (line, back) = wrap.pos_at(&buffer, row, cell);
            assert_eq!((line, back), (0, col), "column {col}");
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

#[cfg(test)]
mod benchmark {
    use super::*;
    use std::time::Instant;

    #[test]
    #[ignore = "benchmark: run with --release"]
    fn arabic_wrap_build_benchmark() {
        let line = "سطر عربي مع English words 123 و رموز \\command{قيمة} \n";
        let mut text = String::new();
        for _ in 0..2000 {
            text.push_str(line);
        }
        let buffer = Buffer::from_text(&text);
        let start = Instant::now();
        let wrap = WrapMap::build(&buffer, 80, 4);
        let build = start.elapsed();
        let start = Instant::now();
        for row in 0..50.min(wrap.total_rows()) {
            let (line, index) = wrap.line_of_row(row);
            let _ = wrap.visual_row(&buffer, line, index);
        }
        let visible = start.elapsed();
        println!(
            "lines={} rows={} build={build:?} visible50={visible:?}",
            buffer.line_count(),
            wrap.total_rows()
        );
        assert!(wrap.total_rows() > 0);
    }
}
