// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! LaTeX colouring.
//!
//! A hand-written scanner instead of a general regex highlighter: LaTeX is a
//! small language, the rules are stable, and the scanner keeps a keystroke
//! under a millisecond where syntect took tens of milliseconds. Colours come
//! from the active theme, so syntax and chrome always agree.

use ratatui::style::{Modifier, Style};

use crate::doc::buffer::Buffer;
use crate::ui::theme::Theme;

#[derive(Debug, Clone, Copy)]
pub struct SynSpan {
    /// Character offsets within the line.
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

#[derive(Debug, Default, Clone, Copy)]
struct ScanState {
    verbatim: bool,
}

pub struct SyntaxCache {
    theme_name: String,
    buffer_id: Option<u64>,
    version: u64,
    is_tex: bool,
    lines: Vec<Vec<SynSpan>>,
}

impl SyntaxCache {
    pub fn new(theme_name: &str) -> Self {
        Self {
            theme_name: theme_name.to_string(),
            buffer_id: None,
            version: u64::MAX,
            is_tex: true,
            lines: Vec::new(),
        }
    }

    pub fn prepare(&mut self, buffer: &Buffer, theme: &Theme, theme_name: &str, is_tex: bool) {
        if self.theme_name != theme_name {
            self.theme_name = theme_name.to_string();
            self.buffer_id = None;
        }

        if self.buffer_id == Some(buffer.id())
            && self.version == buffer.version()
            && self.is_tex == is_tex
        {
            return;
        }

        self.lines = highlight(buffer, theme, is_tex);
        self.buffer_id = Some(buffer.id());
        self.version = buffer.version();
        self.is_tex = is_tex;
    }

    pub fn line(&self, line: usize) -> &[SynSpan] {
        self.lines.get(line).map_or(&[], Vec::as_slice)
    }
}

fn highlight(buffer: &Buffer, theme: &Theme, is_tex: bool) -> Vec<Vec<SynSpan>> {
    let mut lines = Vec::with_capacity(buffer.line_count());
    if !is_tex {
        for _ in 0..buffer.line_count() {
            lines.push(Vec::new());
        }
        return lines;
    }

    let mut state = ScanState::default();
    for line in 0..buffer.line_count() {
        lines.push(scan_line(&buffer.line_str(line), theme, &mut state));
    }
    lines
}

fn scan_line(line: &str, theme: &Theme, state: &mut ScanState) -> Vec<SynSpan> {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut spans = Vec::new();

    let plain = Style::default().fg(theme.fg);
    let command = Style::default().fg(theme.accent);
    let environment = Style::default().fg(theme.ok);
    let comment = Style::default()
        .fg(theme.dim)
        .add_modifier(Modifier::ITALIC);
    let math = Style::default().fg(theme.stale);
    let punct = Style::default().fg(theme.dim);

    if state.verbatim {
        push(&mut spans, 0, len, comment);
        if line.contains("\\end{verbatim}") || line.contains("\\end{lstlisting}") {
            state.verbatim = false;
        }
        return spans;
    }

    let mut plain_start = 0;
    let mut i = 0;

    while i < len {
        let ch = chars[i];

        if ch == '%' && !escaped(&chars, i) {
            push(&mut spans, plain_start, i, plain);
            push(&mut spans, i, len, comment);
            return spans;
        }

        if ch == '\\' {
            push(&mut spans, plain_start, i, plain);
            let start = i;
            i += 1;
            if i < len && chars[i].is_ascii_alphabetic() {
                while i < len && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
            } else if i < len {
                i += 1;
            }
            let name: String = chars[start + 1..i].iter().collect();
            push(&mut spans, start, i, command);

            if (name == "begin" || name == "end") && i < len && chars[i] == '{' {
                let brace = i;
                let mut close = i + 1;
                while close < len && chars[close] != '}' {
                    close += 1;
                }
                let env_end = close.min(len);
                push(&mut spans, brace, brace + 1, punct);
                push(&mut spans, brace + 1, env_end, environment);
                if close < len {
                    push(&mut spans, close, close + 1, punct);
                }
                let env: String = chars[brace + 1..env_end].iter().collect();
                if name == "begin" && matches!(env.as_str(), "verbatim" | "lstlisting" | "Verbatim")
                {
                    state.verbatim = true;
                }
                i = if close < len { close + 1 } else { len };
            }

            plain_start = i;
            continue;
        }

        if ch == '$' {
            push(&mut spans, plain_start, i, plain);
            let start = i;
            i += 1;
            if i < len && chars[i] == '$' {
                i += 1;
            }
            push(&mut spans, start, i, math);
            plain_start = i;
            continue;
        }

        if matches!(ch, '{' | '}' | '[' | ']' | '(' | ')' | '&') {
            push(&mut spans, plain_start, i, plain);
            push(&mut spans, i, i + 1, punct);
            plain_start = i + 1;
        }

        i += 1;
    }

    push(&mut spans, plain_start, len, plain);
    spans
}

fn push(spans: &mut Vec<SynSpan>, start: usize, end: usize, style: Style) {
    if end > start {
        spans.push(SynSpan { start, end, style });
    }
}

fn escaped(chars: &[char], index: usize) -> bool {
    let mut backslashes = 0;
    let mut i = index;
    while i > 0 && chars[i - 1] == '\\' {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        crate::ui::theme::frost()
    }

    fn scan(line: &str) -> Vec<SynSpan> {
        scan_line(line, &theme(), &mut ScanState::default())
    }

    #[test]
    fn commands_are_coloured() {
        let spans = scan("\\section{Hello}");
        let first = spans.first().expect("spans");
        assert_eq!((first.start, first.end), (0, 8));
        assert_eq!(first.style.fg, Some(theme().accent));
    }

    #[test]
    fn comments_run_to_the_end() {
        let spans = scan("text % note");
        let last = spans.last().expect("spans");
        assert_eq!((last.start, last.end), (5, 11));
        assert_eq!(last.style.fg, Some(theme().dim));
    }

    #[test]
    fn escaped_percent_is_not_a_comment() {
        let spans = scan("50\\% done");
        assert!(spans.iter().all(|span| span.style.fg != Some(theme().dim)));
    }

    #[test]
    fn environment_names_are_coloured() {
        let spans = scan("\\begin{equation}");
        let env = spans
            .iter()
            .find(|span| span.start == 7 && span.end == 15)
            .expect("environment span");
        assert_eq!(env.style.fg, Some(theme().ok));
    }

    #[test]
    fn math_delimiters_are_coloured() {
        let spans = scan("$x + y$");
        assert_eq!(spans.first().unwrap().style.fg, Some(theme().stale));
        assert_eq!(spans.last().unwrap().style.fg, Some(theme().stale));
    }

    #[test]
    fn verbatim_state_carries_between_lines() {
        let mut state = ScanState::default();
        let first = scan_line("\\begin{verbatim}", &theme(), &mut state);
        assert!(state.verbatim);
        assert!(!first.is_empty());
        let body = scan_line("\\not a command", &theme(), &mut state);
        assert_eq!(body.len(), 1);
        assert!(state.verbatim);
        scan_line("\\end{verbatim}", &theme(), &mut state);
        assert!(!state.verbatim);
    }

    #[test]
    fn spans_stay_inside_the_line() {
        let line = "محمد \\alpha % تعليق";
        let spans = scan(line);
        let length = line.chars().count();
        for span in spans {
            assert!(span.start < span.end);
            assert!(span.end <= length);
        }
    }

    #[test]
    fn cache_reuses_the_same_version() {
        let buffer = Buffer::from_text("\\alpha\n");
        let theme = theme();
        let mut cache = SyntaxCache::new("frost");
        cache.prepare(&buffer, &theme, "frost", true);
        let first = cache.line(0).len();
        cache.prepare(&buffer, &theme, "frost", true);
        assert_eq!(cache.line(0).len(), first);
    }
}
