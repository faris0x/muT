// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Undo and redo.
//!
//! A transaction is recorded after it has been applied. Undo replays it
//! backwards, redo replays it forwards. Adjacent typing, backspaces and
//! deletes coalesce into one step inside a short window, the way an editor
//! should feel.

use std::time::{Duration, Instant};

use crate::doc::buffer::Buffer;
use crate::doc::cursor::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Typing,
    Insert,
    Backspace,
    Delete,
    Other,
}

#[derive(Debug, Clone)]
pub struct Edit {
    /// Character index in the buffer before this edit.
    pub at: usize,
    pub removed: String,
    pub inserted: String,
}

impl Edit {
    fn inserted_len(&self) -> usize {
        self.inserted.chars().count()
    }

    fn removed_len(&self) -> usize {
        self.removed.chars().count()
    }

    fn apply(&self, buffer: &mut Buffer) {
        if self.removed_len() > 0 {
            buffer.remove(self.at, self.at + self.removed_len());
        }
        if !self.inserted.is_empty() {
            buffer.insert(self.at, &self.inserted);
        }
    }

    fn revert(&self, buffer: &mut Buffer) {
        if self.inserted_len() > 0 {
            buffer.remove(self.at, self.at + self.inserted_len());
        }
        if !self.removed.is_empty() {
            buffer.insert(self.at, &self.removed);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub edits: Vec<Edit>,
    pub cursor_before: Cursor,
    pub cursor_after: Cursor,
    pub group: Group,
}

impl Transaction {
    pub fn apply(&self, buffer: &mut Buffer) {
        for edit in &self.edits {
            edit.apply(buffer);
        }
    }

    pub fn revert(&self, buffer: &mut Buffer) {
        for edit in self.edits.iter().rev() {
            edit.revert(buffer);
        }
    }
}

pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    saved: Option<usize>,
    last_time: Option<Instant>,
    coalesce_window: Duration,
    max_len: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    pub fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            saved: Some(0),
            last_time: None,
            coalesce_window: Duration::from_millis(700),
            max_len: 2000,
        }
    }

    pub fn record(&mut self, transaction: Transaction) {
        self.redo.clear();
        let now = Instant::now();

        if self.coalesce(&transaction, now) {
            self.last_time = Some(now);
            return;
        }

        self.undo.push(transaction);
        if self.undo.len() > self.max_len {
            self.undo.remove(0);
            self.saved = None;
        }
        self.last_time = Some(now);
    }

    fn coalesce(&mut self, transaction: &Transaction, now: Instant) -> bool {
        let position = self.undo.len();
        let within_window = self
            .last_time
            .is_some_and(|time| now.duration_since(time) < self.coalesce_window);
        if !within_window {
            return false;
        }

        let Some(last) = self.undo.last_mut() else {
            return false;
        };
        if last.group != transaction.group {
            return false;
        }

        let merged = match transaction.group {
            Group::Typing => {
                let (Some(previous), Some(next)) = (last.edits.last(), transaction.edits.first())
                else {
                    return false;
                };
                let joins = next.inserted.chars().count() == 1
                    && !previous.inserted.contains('\n')
                    && !next.inserted.contains('\n')
                    && previous.at + previous.inserted.chars().count() == next.at;
                if !joins {
                    return false;
                }
                let Some(previous) = last.edits.last_mut() else {
                    return false;
                };
                previous.inserted.push_str(&next.inserted);
                last.cursor_after = transaction.cursor_after;
                true
            }
            Group::Backspace | Group::Delete => {
                let (Some(previous), Some(next)) = (last.edits.last(), transaction.edits.first())
                else {
                    return false;
                };
                if !previous.inserted.is_empty() || !next.inserted.is_empty() {
                    return false;
                }
                let joins = match transaction.group {
                    Group::Backspace => next.at + next.removed_len() == previous.at,
                    _ => next.at == previous.at,
                };
                if !joins {
                    return false;
                }
                let Some(previous) = last.edits.last_mut() else {
                    return false;
                };
                let mut removed = next.removed.clone();
                removed.push_str(&previous.removed);
                previous.removed = removed;
                previous.at = next.at;
                last.cursor_after = transaction.cursor_after;
                true
            }
            Group::Insert | Group::Other => false,
        };

        if merged && self.saved == Some(position) {
            self.saved = None;
        }
        merged
    }

    pub fn undo(&mut self, buffer: &mut Buffer) -> Option<Cursor> {
        let transaction = self.undo.pop()?;
        transaction.revert(buffer);
        let cursor = transaction.cursor_before;
        self.redo.push(transaction);
        self.last_time = None;
        Some(cursor)
    }

    pub fn redo(&mut self, buffer: &mut Buffer) -> Option<Cursor> {
        let transaction = self.redo.pop()?;
        transaction.apply(buffer);
        let cursor = transaction.cursor_after;
        self.undo.push(transaction);
        self.last_time = None;
        Some(cursor)
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.undo.len());
    }

    pub fn is_modified(&self) -> bool {
        self.saved != Some(self.undo.len())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(text: &str) -> Transaction {
        let at = 0;
        let cursor_before = Cursor { line: 0, col: 0 };
        let cursor_after = Cursor {
            line: 0,
            col: text.chars().count(),
        };
        Transaction {
            edits: vec![Edit {
                at,
                removed: String::new(),
                inserted: text.to_string(),
            }],
            cursor_before,
            cursor_after,
            group: Group::Typing,
        }
    }

    #[test]
    fn undo_redo_restores_text_and_cursor() {
        let mut buffer = Buffer::new();
        let mut history = History::new();

        let first = insert("ab");
        first.apply(&mut buffer);
        history.record(first);
        let mut second = insert("cd");
        second.edits[0].at = 2;
        second.cursor_before = Cursor { line: 0, col: 2 };
        second.cursor_after = Cursor { line: 0, col: 4 };
        second.apply(&mut buffer);
        history.record(second);

        assert_eq!(buffer.text(), "abcd");
        let cursor = history.undo(&mut buffer).unwrap();
        assert_eq!(buffer.text(), "ab");
        assert_eq!(cursor, Cursor { line: 0, col: 2 });
        history.redo(&mut buffer);
        assert_eq!(buffer.text(), "abcd");
    }

    #[test]
    fn typing_coalesces_within_the_window() {
        let mut buffer = Buffer::new();
        let mut history = History::new();
        for (index, ch) in "abc".chars().enumerate() {
            let mut transaction = insert(&ch.to_string());
            transaction.edits[0].at = index;
            transaction.cursor_after.col = index + 1;
            transaction.apply(&mut buffer);
            history.record(transaction);
        }
        assert_eq!(buffer.text(), "abc");
        history.undo(&mut buffer);
        assert_eq!(buffer.text(), "");
        assert!(!history.can_undo());
    }

    #[test]
    fn saved_position_survives_undo() {
        let mut buffer = Buffer::new();
        let mut history = History::new();
        assert!(!history.is_modified());

        let transaction = insert("a");
        transaction.apply(&mut buffer);
        history.record(transaction);
        assert!(history.is_modified());

        history.mark_saved();
        assert!(!history.is_modified());

        history.undo(&mut buffer);
        assert!(history.is_modified());
    }
}
