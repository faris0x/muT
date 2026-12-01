// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Delimiter pairing.
//!
//! LaTeX is full of paired delimiters: braces, optional arguments, inline and
//! display math, and `\left`/`\right`. Typing an opener closes it, and typing
//! a closer just moves over the one already there.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Insert text at the cursor and place the cursor `cursor` chars into it.
    Insert { text: String, cursor: usize },
    /// Replace `before` characters before the cursor and `after` after it.
    Replace {
        before: usize,
        after: usize,
        text: String,
        cursor: usize,
    },
    /// Move the cursor right over existing closing delimiters.
    StepOver(usize),
}

/// What typing `ch` should do given the text on either side of the cursor.
///
/// `editable` is false inside comments and verbatim blocks; `has_selection`
/// disables pairing because typing replaces the selection.
pub fn typed(
    ch: char,
    before: &str,
    after: &str,
    editable: bool,
    has_selection: bool,
) -> Option<Action> {
    if !editable || has_selection {
        return None;
    }

    match ch {
        '}' | ']' | ')' => after.starts_with(ch).then_some(Action::StepOver(1)),
        '$' => {
            if before.ends_with('$') && after.starts_with('$') {
                // A single-dollar pair becomes display math.
                Some(Action::Replace {
                    before: 1,
                    after: 1,
                    text: "$$$$".to_string(),
                    cursor: 2,
                })
            } else if after.starts_with('$') {
                let count = after.chars().take_while(|next| *next == '$').count().min(2);
                Some(Action::StepOver(count))
            } else {
                Some(Action::Insert {
                    text: "$$".to_string(),
                    cursor: 1,
                })
            }
        }
        '{' => {
            if before.ends_with("\\left\\") {
                Some(Action::Insert {
                    text: "{\\right\\}".to_string(),
                    cursor: 1,
                })
            } else {
                Some(Action::Insert {
                    text: "{}".to_string(),
                    cursor: 1,
                })
            }
        }
        '[' => {
            if before.ends_with("\\left") {
                Some(Action::Insert {
                    text: "[\\right]".to_string(),
                    cursor: 1,
                })
            } else if trailing_backslashes(before) == 1 {
                Some(Action::Replace {
                    before: 1,
                    after: 0,
                    text: "\\[\\]".to_string(),
                    cursor: 2,
                })
            } else {
                Some(Action::Insert {
                    text: "[]".to_string(),
                    cursor: 1,
                })
            }
        }
        '(' => {
            if before.ends_with("\\left") {
                Some(Action::Insert {
                    text: "(\\right)".to_string(),
                    cursor: 1,
                })
            } else if trailing_backslashes(before) == 1 {
                Some(Action::Replace {
                    before: 1,
                    after: 0,
                    text: "\\(\\)".to_string(),
                    cursor: 2,
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

fn trailing_backslashes(text: &str) -> usize {
    text.chars().rev().take_while(|ch| *ch == '\\').count()
}

/// False inside a comment or a verbatim-like environment.
pub fn editable(text: &str, char_index: usize) -> bool {
    const IGNORED: [&str; 5] = ["verbatim", "verbatim*", "lstlisting", "minted", "comment"];
    let bytes = text.as_bytes();
    let limit = text
        .char_indices()
        .nth(char_index)
        .map_or(bytes.len(), |(index, _)| index);
    let mut i = 0;
    let mut verbatim: Option<String> = None;

    while i < limit {
        if bytes[i] == b'%' && !escaped(bytes, i) {
            while i < limit && bytes[i] != b'\n' {
                i += 1;
            }
            if i >= limit {
                return false;
            }
            continue;
        }
        if bytes[i] == b'\\' {
            if let Some((word, after)) = control_word(text, i) {
                if matches!(word.as_str(), "begin" | "end") {
                    if let Some((name, after_group)) = braced_at(text, after) {
                        let name = name.trim().to_string();
                        if word == "begin" {
                            if IGNORED.contains(&name.as_str()) {
                                verbatim = Some(name);
                            }
                        } else if verbatim.as_deref() == Some(name.as_str()) {
                            verbatim = None;
                        }
                        i = after_group;
                        continue;
                    }
                }
                i = after;
                continue;
            }
        }
        i += 1;
    }
    verbatim.is_none()
}

fn control_word(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    (i > start + 1).then(|| (text[start + 1..i].to_string(), i))
}

fn braced_at(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut j = i;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => {
                j += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[i + 1..j].to_string(), j + 1));
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

fn escaped(bytes: &[u8], index: usize) -> bool {
    let mut count = 0;
    let mut i = index;
    while i > 0 && bytes[i - 1] == b'\\' {
        count += 1;
        i -= 1;
    }
    count % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed_at(ch: char, before: &str, after: &str) -> Option<Action> {
        typed(ch, before, after, true, false)
    }

    #[test]
    fn braces_pair_and_close() {
        assert_eq!(
            typed_at('{', "", ""),
            Some(Action::Insert {
                text: "{}".into(),
                cursor: 1
            })
        );
        assert_eq!(typed_at('}', "{", "}"), Some(Action::StepOver(1)));
    }

    #[test]
    fn brackets_and_math_delimiters_pair() {
        assert_eq!(
            typed_at('[', "", ""),
            Some(Action::Insert {
                text: "[]".into(),
                cursor: 1
            })
        );
        assert_eq!(
            typed_at('[', "\\", ""),
            Some(Action::Replace {
                before: 1,
                after: 0,
                text: "\\[\\]".into(),
                cursor: 2
            })
        );
        assert_eq!(
            typed_at('(', "\\", ""),
            Some(Action::Replace {
                before: 1,
                after: 0,
                text: "\\(\\)".into(),
                cursor: 2
            })
        );
    }

    #[test]
    fn left_right_pairs() {
        assert_eq!(
            typed_at('(', "\\left", ""),
            Some(Action::Insert {
                text: "(\\right)".into(),
                cursor: 1
            })
        );
        assert_eq!(
            typed_at('{', "\\left\\", ""),
            Some(Action::Insert {
                text: "{\\right\\}".into(),
                cursor: 1
            })
        );
    }

    #[test]
    fn dollars_promote_to_display_math() {
        assert_eq!(
            typed_at('$', "", ""),
            Some(Action::Insert {
                text: "$$".into(),
                cursor: 1
            })
        );
        assert_eq!(
            typed_at('$', "$", "$"),
            Some(Action::Replace {
                before: 1,
                after: 1,
                text: "$$$$".into(),
                cursor: 2
            })
        );
        assert_eq!(typed_at('$', "x", "$$"), Some(Action::StepOver(2)));
    }

    #[test]
    fn comments_and_verbatim_do_not_pair() {
        assert!(!editable("text % note", 8));
        assert!(editable("text % note", 2));
        let text = "\\begin{verbatim}\n{}\n\\end{verbatim}\nafter";
        assert!(!editable(text, 20));
        assert!(editable(text, text.chars().count()));
    }

    #[test]
    fn a_selection_disables_pairing() {
        assert!(typed('{', "", "", true, true).is_none());
    }
}
