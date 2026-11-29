// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Text helpers. Every public column in muT counts characters, and movement
//! happens in grapheme clusters so a cursor can never land inside one.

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
    for ch in text.chars() {
        col += char_width(ch, col, tab_width);
    }
    col
}

/// Display width of the first `char_col` characters.
pub fn width_upto(text: &str, char_col: usize, tab_width: usize) -> usize {
    let mut col = 0;
    for ch in text.chars().take(char_col) {
        col += char_width(ch, col, tab_width);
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
    let mut out = String::with_capacity(text.len());
    let mut col = 0;
    for ch in text.chars() {
        if ch == '\t' {
            let cells = char_width(ch, col, tab_width);
            for _ in 0..cells {
                out.push(' ');
            }
            col += cells;
        } else if !ch.is_control() {
            out.push(ch);
            col += char_width(ch, col, tab_width);
        }
    }
    out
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
        assert_eq!(expand_tabs("\u{7}", 4), "");
    }

    #[test]
    fn slice_chars_is_char_based() {
        assert_eq!(slice_chars("سلام", 1, 3), "لا");
    }
}
