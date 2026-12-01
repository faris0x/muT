// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Search and replace helpers. All offsets are character offsets unless the
//! function says otherwise.

/// Number of non-overlapping occurrences.
pub fn count_matches(text: &str, query: &str) -> usize {
    if query.is_empty() {
        0
    } else {
        text.match_indices(query).count()
    }
}

/// Replace every non-overlapping occurrence in one pass over the original
/// text, so a replacement containing the query cannot loop.
pub fn replace_all(text: &str, query: &str, replacement: &str) -> (String, usize) {
    if query.is_empty() {
        return (text.to_string(), 0);
    }

    let mut output = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0;

    for (index, _) in text.match_indices(query) {
        output.push_str(&text[last..index]);
        output.push_str(replacement);
        last = index + query.len();
        count += 1;
    }
    output.push_str(&text[last..]);

    (output, count)
}

/// Character offset of the match at or after `from`, wrapping once.
pub fn find_from(text: &str, query: &str, from: usize) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let total = text.chars().count();
    let from = from.min(total);
    let byte = text
        .char_indices()
        .nth(from)
        .map_or(text.len(), |(byte, _)| byte);

    if let Some(offset) = text[byte..].find(query) {
        return Some(from + text[byte..byte + offset].chars().count());
    }
    text[..byte]
        .find(query)
        .map(|offset| text[..offset].chars().count())
}

/// Character offset of the match at or before `from`, wrapping once.
pub fn find_back_from(text: &str, query: &str, from: usize) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let total = text.chars().count();
    let from = from.min(total);
    let byte = text
        .char_indices()
        .nth(from)
        .map_or(text.len(), |(byte, _)| byte);
    if let Some(offset) = text[..byte].rfind(query) {
        return Some(text[..offset].chars().count());
    }
    text[byte..]
        .rfind(query)
        .map(|offset| text[..byte + offset].chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_occurrence() {
        assert_eq!(count_matches("foo bar foo baz foo", "foo"), 3);
        assert_eq!(count_matches("anything", ""), 0);
    }

    #[test]
    fn replaces_each_occurrence() {
        let (text, count) = replace_all("foo bar foo", "foo", "qux");
        assert_eq!(text, "qux bar qux");
        assert_eq!(count, 2);
    }

    #[test]
    fn replacement_may_contain_the_query() {
        let (text, count) = replace_all("a a", "a", "aa");
        assert_eq!(text, "aa aa");
        assert_eq!(count, 2);
    }

    #[test]
    fn empty_query_changes_nothing() {
        let (text, count) = replace_all("alpha", "", "beta");
        assert_eq!(text, "alpha");
        assert_eq!(count, 0);
    }

    #[test]
    fn unicode_offsets_stay_in_characters() {
        let (text, count) = replace_all("café café", "café", "tea");
        assert_eq!(text, "tea tea");
        assert_eq!(count, 2);
    }

    #[test]
    fn find_starts_at_the_cursor_and_wraps() {
        let text = "alpha beta alpha";
        assert_eq!(find_from(text, "alpha", 1), Some(11));
        assert_eq!(find_from(text, "alpha", 12), Some(0));
        assert_eq!(find_from(text, "missing", 0), None);
        assert_eq!(find_from(text, "", 0), None);
    }

    #[test]
    fn backward_find_wraps() {
        let text = "alpha beta alpha";
        assert_eq!(find_back_from(text, "alpha", 10), Some(0));
        assert_eq!(find_back_from(text, "alpha", 11), Some(0));
        assert_eq!(find_back_from(text, "alpha", 0), Some(11));
    }

    #[test]
    fn find_returns_character_offsets_after_arabic() {
        let text = "سلام beta";
        assert_eq!(find_from(text, "beta", 0), Some(5));
    }
}
