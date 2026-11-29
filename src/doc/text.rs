// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Text helpers. Every public column in muT counts characters, and movement
//! happens in grapheme clusters so a cursor can never land inside one.
//!
//! A cluster with no width of its own, such as an orphan combining mark, is
//! given one cell and drawn with a dotted circle. That keeps the screen and
//! the cursor map in agreement.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

/// Byte offset of a character offset. Clamps to the end of the string.
pub fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map_or(text.len(), |(byte, _)| byte)
}

/// Character offset of a byte offset. The byte offset must be a boundary.
pub fn byte_to_char(text: &str, byte_idx: usize) -> usize {
    text.char_indices()
        .take_while(|(byte, _)| *byte < byte_idx)
        .count()
}

/// Character offset of the grapheme boundary before `col`.
pub fn prev_grapheme(text: &str, col: usize) -> usize {
    if col == 0 {
        return 0;
    }
    let byte = char_to_byte(text, col);
    let mut previous = 0;
    for (start, _) in text.grapheme_indices(true) {
        if start >= byte {
            break;
        }
        previous = start;
    }
    byte_to_char(text, previous)
}

/// Character offset of the grapheme boundary after `col`.
pub fn next_grapheme(text: &str, col: usize) -> usize {
    let byte = char_to_byte(text, col);
    for (start, _) in text.grapheme_indices(true) {
        if start > byte {
            return byte_to_char(text, start);
        }
    }
    text.chars().count()
}

/// Character offsets of every grapheme boundary, including zero and the end.
pub fn grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut boundaries: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(byte, _)| byte_to_char(text, byte))
        .collect();
    let end = text.chars().count();
    if boundaries.last().copied() != Some(end) {
        boundaries.push(end);
    }
    boundaries
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grapheme {
    pub start: usize,
    pub end: usize,
    /// Width at column zero. Tabs are measured where they are drawn.
    pub width: usize,
    pub tab: bool,
    pub space: bool,
}

/// Grapheme clusters with character offsets.
pub fn graphemes(text: &str) -> Vec<Grapheme> {
    let mut index = 0;
    let mut out = Vec::new();
    for cluster in text.graphemes(true) {
        let start = index;
        index += cluster.chars().count();
        let tab = cluster == "\t";
        let width = if tab {
            0
        } else {
            let cells: usize = cluster
                .chars()
                .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
                .sum();
            cells.max(1)
        };
        let space = cluster.chars().next().is_some_and(char::is_whitespace);
        out.push(Grapheme {
            start,
            end: index,
            width,
            tab,
            space,
        });
    }
    out
}

/// Cells a grapheme occupies when it starts at `col`.
pub fn grapheme_cells(grapheme: &Grapheme, col: usize, tab_width: usize) -> usize {
    if grapheme.tab {
        let tab = tab_width.max(1);
        tab - (col % tab)
    } else {
        grapheme.width
    }
}

/// Cells a character occupies at a given column, with tab stops.
pub fn char_width(ch: char, col: usize, tab_width: usize) -> usize {
    match ch {
        '\t' => {
            let tab = tab_width.max(1);
            tab - (col % tab)
        }
        ch if ch.is_control() => 0,
        ch => UnicodeWidthChar::width(ch).unwrap_or(0),
    }
}

/// Display width of a string starting at column zero.
pub fn width(text: &str, tab_width: usize) -> usize {
    let mut col = 0;
    for grapheme in graphemes(text) {
        col += grapheme_cells(&grapheme, col, tab_width);
    }
    col
}

/// Display width of the first `char_col` characters.
pub fn width_upto(text: &str, char_col: usize, tab_width: usize) -> usize {
    let mut col = 0;
    for grapheme in graphemes(text) {
        if grapheme.end > char_col {
            break;
        }
        col += grapheme_cells(&grapheme, col, tab_width);
    }
    col
}

/// A character range as a string.
pub fn slice_chars(text: &str, start: usize, end: usize) -> String {
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

/// Replace tabs with spaces and drop control characters, so the result can be
/// handed to the terminal without moving the cursor.
pub fn expand_tabs(text: &str, tab_width: usize) -> String {
    expand_tabs_from(text, tab_width, 0).0
}

/// Same, starting from an existing display column. Returns the expanded text
/// and the column after it.
pub fn expand_tabs_from(text: &str, tab_width: usize, start_col: usize) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut col = start_col;
    for cluster in text.graphemes(true) {
        if cluster == "\t" {
            let cells = char_width('\t', col, tab_width);
            for _ in 0..cells {
                out.push(' ');
            }
            col += cells;
            continue;
        }

        let cleaned: String = cluster.chars().filter(|ch| !ch.is_control()).collect();
        if cleaned.is_empty() {
            out.push('◌');
            col += 1;
            continue;
        }
        let cells: usize = cleaned
            .chars()
            .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
            .sum();
        if cells == 0 {
            out.push('◌');
            out.push_str(&cleaned);
            col += 1;
        } else {
            out.push_str(&cleaned);
            col += cells;
        }
    }
    (out, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphemes_move_over_combining_marks() {
        let text = "e\u{301}x";
        assert_eq!(prev_grapheme(text, 1), 0);
        assert_eq!(next_grapheme(text, 1), 2);
        assert_eq!(next_grapheme(text, 0), 2);
    }

    #[test]
    fn graphemes_move_over_flag_emoji() {
        let text = "a🇸🇾b";
        assert_eq!(next_grapheme(text, 1), 3);
        assert_eq!(prev_grapheme(text, 3), 1);
    }

    #[test]
    fn graphemes_move_over_arabic_letters() {
        let text = "سلام";
        let mut col = 0;
        let mut seen = Vec::new();
        loop {
            seen.push(col);
            let next = next_grapheme(text, col);
            if next == col {
                break;
            }
            col = next;
        }
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn widths_account_for_wide_characters_and_tabs() {
        assert_eq!(width("abc", 4), 3);
        assert_eq!(width("\t", 4), 4);
        assert_eq!(width("a\t", 4), 4);
        assert_eq!(width("日本語", 4), 6);
        assert_eq!(width_upto("日本語", 1, 4), 2);
    }

    #[test]
    fn orphan_marks_take_one_cell() {
        assert_eq!(width("\u{301}", 4), 1);
        assert_eq!(expand_tabs("\u{301}", 4), "◌\u{301}");
        assert_eq!(width("e\u{301}", 4), 1);
    }

    #[test]
    fn byte_and_char_offsets_agree() {
        let text = "aسb";
        assert_eq!(char_to_byte(text, 0), 0);
        assert_eq!(char_to_byte(text, 1), 1);
        assert_eq!(char_to_byte(text, 2), 3);
        assert_eq!(char_to_byte(text, 3), 4);
        assert_eq!(byte_to_char(text, 3), 2);
        assert_eq!(byte_to_char(text, 4), 3);
    }

    #[test]
    fn expand_tabs_keeps_columns() {
        assert_eq!(expand_tabs("a\tb", 4), "a   b");
        assert_eq!(expand_tabs("\u{7}", 4), "◌");
        let (text, col) = expand_tabs_from("\tb", 4, 2);
        assert_eq!(text, "  b");
        assert_eq!(col, 5);
    }

    #[test]
    fn slice_chars_is_char_based() {
        assert_eq!(slice_chars("سلام", 1, 3), "لا");
    }

    #[test]
    fn grapheme_boundaries_include_the_end() {
        assert_eq!(grapheme_boundaries("e\u{301}x"), vec![0, 2, 3]);
        assert_eq!(grapheme_boundaries(""), vec![0]);
    }
}
