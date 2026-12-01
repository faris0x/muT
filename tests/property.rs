// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Randomised checks for the document layer.
//!
//! These are not tied to a property-testing framework on purpose: the suite
//! runs in the normal test loop and stays fast. Every case is deterministic
//! from a fixed seed, so a failure is reproducible.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use r#mut::app::App;
use r#mut::doc::buffer::Buffer;
use r#mut::doc::cursor::Cursor;
use r#mut::doc::text;
use r#mut::doc::wrap::WrapMap;

const ALPHABET: &[char] = &[
    'a', 'Z', ' ', 'س', 'ل', 'ا', 'م', '日', 'é', '\u{301}', '\t', '🙂', '-', '\\',
];

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            usize::try_from(self.next() % u64::try_from(n).unwrap_or(1)).unwrap_or(0)
        }
    }
}

fn random_text(rng: &mut Rng, count: usize) -> String {
    (0..count)
        .map(|_| ALPHABET[rng.below(ALPHABET.len())])
        .collect()
}

fn sample_indices(total: usize) -> Vec<usize> {
    let mut indices = vec![0, total];
    for step in 1..8 {
        indices.push(total.saturating_mul(step) / 8);
    }
    indices.sort_unstable();
    indices.dedup();
    indices
}

#[test]
fn buffer_edits_match_a_string_model() {
    for seed in 1..=40 {
        let mut rng = Rng::new(seed);
        let count = rng.below(40);
        let mut chars: Vec<char> = random_text(&mut rng, count).chars().collect();
        let mut buffer = Buffer::from_text(&chars.iter().collect::<String>());

        for _ in 0..120 {
            match rng.below(3) {
                0 => {
                    let at = rng.below(chars.len() + 1);
                    let count = 1 + rng.below(3);
                    let text = random_text(&mut rng, count);
                    buffer.insert(at, &text);
                    let inserted: Vec<char> = text.chars().collect();
                    chars.splice(at..at, inserted);
                }
                1 => {
                    let mut start = rng.below(chars.len() + 1);
                    let mut end = rng.below(chars.len() + 1);
                    if start > end {
                        std::mem::swap(&mut start, &mut end);
                    }
                    buffer.remove(start, end);
                    chars.drain(start..end);
                }
                _ => {
                    let at = rng.below(chars.len() + 1);
                    buffer.insert(at, "\n");
                    chars.insert(at, '\n');
                }
            }

            let expected: String = chars.iter().collect();
            assert_eq!(buffer.text(), expected, "seed {seed}");

            for index in sample_indices(buffer.len_chars()) {
                let line = buffer.line_of_char(index);
                let col = buffer.col_of_char(index);
                assert_eq!(
                    buffer.char_index(line, col),
                    index,
                    "seed {seed}, position {index}"
                );
                assert!(line < buffer.line_count());
                assert!(col <= buffer.line_char_len(line));
            }
        }
    }
}

#[test]
fn cursor_moves_without_leaving_the_document() {
    let mut rng = Rng::new(7);
    let text = random_text(&mut rng, 120);
    let mut app = App::with_size(None, 60, 24);
    app.buffer = Buffer::from_text(&text);
    app.rebuild_wrap();

    let mut keys: Vec<KeyEvent> = vec![
        KeyEvent::new(KeyCode::Left, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Right, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Home, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::End, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT),
        KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT),
        KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT),
        KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT),
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
    ];
    for ch in ALPHABET {
        keys.push(KeyEvent::new(KeyCode::Char(*ch), KeyModifiers::NONE));
    }

    for _ in 0..600 {
        let key = keys[rng.below(keys.len())];
        app.handle_key(key);

        assert!(app.cursor.line < app.buffer.line_count());
        assert!(app.cursor.col <= app.buffer.line_char_len(app.cursor.line));

        let (row, col) = app.wrap.cursor_at(&app.buffer, app.cursor);
        let (line, back) = app.wrap.pos_at(&app.buffer, row, col);
        let rtl = app
            .buffer
            .line_str(app.cursor.line)
            .chars()
            .any(|ch| matches!(ch, '\u{0590}'..='\u{08FF}'));
        if rtl {
            assert!(line < app.buffer.line_count());
            assert!(back <= app.buffer.line_char_len(line));
        } else {
            assert_eq!((line, back), (app.cursor.line, app.cursor.col));
        }

        if let Some((start, end)) = app.selection_range() {
            assert!(start < end);
            assert!(end <= app.buffer.len_chars());
            let text = app.selected_text().expect("selection has text");
            assert_eq!(text.chars().count(), end - start);
        }
    }
}

#[test]
fn wrap_maps_every_position_back_to_itself() {
    let mut rng = Rng::new(11);
    for _ in 0..30 {
        let count = rng.below(80);
        let text = random_text(&mut rng, count);
        let buffer = Buffer::from_text(&text);
        let width = 1 + rng.below(30);
        let wrap = WrapMap::build(&buffer, width, 4);

        for line in 0..buffer.line_count() {
            let line_text = buffer.line_str(line);
            if line_text
                .chars()
                .any(|ch| matches!(ch, '\u{0590}'..='\u{08FF}'))
            {
                continue;
            }
            for col in text::grapheme_boundaries(&line_text) {
                let (row, visual) = wrap.cursor_at(&buffer, Cursor { line, col });
                let (back_line, back_col) = wrap.pos_at(&buffer, row, visual);
                assert_eq!(
                    (back_line, back_col),
                    (line, col),
                    "width {width}, text {text:?}, position {line}:{col}"
                );
            }
        }
    }
}
