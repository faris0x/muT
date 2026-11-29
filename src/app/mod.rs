// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Application shell: state, event loop and key dispatch.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::commands;
use crate::doc::buffer::Buffer;
use crate::doc::cursor::Cursor;
use crate::doc::history::{Edit, Group, History, Transaction};
use crate::doc::text;
use crate::doc::wrap::WrapMap;
use crate::term;
use crate::ui;

const POLL_TIMEOUT: Duration = Duration::from_millis(50);
const MESSAGE_TIME: Duration = Duration::from_secs(5);
pub const TAB_WIDTH: usize = 4;

pub struct App {
    pub running: bool,
    pub dirty: bool,
    pub buffer: Buffer,
    pub cursor: Cursor,
    pub scroll: usize,
    pub wrap: WrapMap,
    pub history: History,
    pub width: u16,
    pub height: u16,
    goal: Option<usize>,
    message: Option<(String, Instant)>,
}

impl App {
    pub fn new(target: Option<PathBuf>) -> Self {
        let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
        Self::with_size(target, width, height)
    }

    pub fn with_size(target: Option<PathBuf>, width: u16, height: u16) -> Self {
        let mut buffer = Buffer::new();
        let mut message = None;

        if let Some(path) = target {
            if path.is_dir() {
                message = Some((
                    "Directories arrive with the workspace in phase 6".to_string(),
                    Instant::now() + MESSAGE_TIME,
                ));
            } else {
                match Buffer::load(&path) {
                    Ok(loaded) => buffer = loaded,
                    Err(error) => {
                        message = Some((
                            format!("Cannot open {}: {error}", path.display()),
                            Instant::now() + MESSAGE_TIME,
                        ));
                        tracing::warn!(%error, path = %path.display(), "open failed");
                    }
                }
            }
        }

        let mut app = Self {
            running: true,
            dirty: true,
            buffer,
            cursor: Cursor::new(),
            scroll: 0,
            wrap: WrapMap::build(&Buffer::new(), 1, TAB_WIDTH),
            history: History::new(),
            width,
            height,
            goal: None,
            message,
        };
        app.history.mark_saved();
        app.rebuild_wrap();
        app
    }

    pub fn run(&mut self) -> Result<()> {
        let (guard, mut tui) = term::TerminalGuard::enter()?;
        let outcome = self.event_loop(&mut tui);
        drop(tui);
        drop(guard);
        outcome
    }

    fn event_loop(&mut self, tui: &mut term::Tui) -> Result<()> {
        while self.running && !term::signals::stop_requested() {
            if self.dirty {
                tui.draw(|frame| ui::render(self, frame))?;
                self.dirty = false;
            }

            if event::poll(POLL_TIMEOUT)? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        self.handle_key(key);
                    }
                    Event::Resize(width, height) => self.resize(width, height),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        self.rebuild_wrap();
        self.ensure_visible();
        self.dirty = true;
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if let Some(spec) = commands::lookup(key) {
            tracing::debug!(command = spec.id, "dispatch");
            match spec.id {
                commands::QUIT => self.running = false,
                commands::REDRAW => self.dirty = true,
                commands::SAVE => self.save(),
                commands::UNDO => self.undo(),
                commands::REDO => self.redo(),
                _ => {}
            }
            self.dirty = true;
            return;
        }

        if key.modifiers != KeyModifiers::NONE && key.modifiers != KeyModifiers::SHIFT {
            return;
        }

        match key.code {
            KeyCode::Char(ch) => self.insert_text(&ch.to_string(), Group::Typing),
            KeyCode::Enter => {
                let indent = self.current_indent();
                self.insert_text(&format!("\n{indent}"), Group::Insert);
            }
            KeyCode::Tab => self.insert_text("    ", Group::Insert),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),
            KeyCode::Up => self.move_rows(1, true),
            KeyCode::Down => self.move_rows(1, false),
            KeyCode::Left => {
                self.cursor.move_left(&self.buffer);
                self.goal = None;
            }
            KeyCode::Right => {
                self.cursor.move_right(&self.buffer);
                self.goal = None;
            }
            KeyCode::Home => {
                self.cursor.move_home();
                self.goal = None;
            }
            KeyCode::End => {
                self.cursor.move_end(&self.buffer);
                self.goal = None;
            }
            KeyCode::PageUp => {
                let rows = self.page_rows();
                self.move_rows(rows, true);
            }
            KeyCode::PageDown => {
                let rows = self.page_rows();
                self.move_rows(rows, false);
            }
            _ => {}
        }

        self.ensure_visible();
        self.dirty = true;
    }

    fn page_rows(&self) -> usize {
        self.editor_rows().saturating_sub(2).max(1)
    }

    fn cursor_at_char(&self, char_idx: usize) -> Cursor {
        let line = self.buffer.line_of_char(char_idx);
        Cursor {
            line,
            col: self.buffer.col_of_char(char_idx),
        }
    }

    fn record(
        &mut self,
        at: usize,
        removed: String,
        inserted: String,
        cursor_before: Cursor,
        cursor_after: Cursor,
        group: Group,
    ) {
        self.history.record(Transaction {
            edits: vec![Edit {
                at,
                removed,
                inserted,
            }],
            cursor_before,
            cursor_after,
            group,
        });
    }

    fn insert_text(&mut self, text: &str, group: Group) {
        if text.is_empty() {
            return;
        }
        let before = self.cursor;
        let at = self.cursor.char_index(&self.buffer);
        self.buffer.insert(at, text);
        let after = self.cursor_at_char(at + text.chars().count());
        self.cursor = after;
        self.record(at, String::new(), text.to_string(), before, after, group);
        self.goal = None;
        self.ensure_visible();
        self.dirty = true;
    }

    fn backspace(&mut self) {
        let before = self.cursor;
        let (at, removed, after) = if self.cursor.col > 0 {
            let line = self.buffer.line_str(self.cursor.line);
            let prev = text::prev_grapheme(&line, self.cursor.col);
            let removed = text::slice_chars(&line, prev, self.cursor.col);
            (
                self.buffer.char_index(self.cursor.line, prev),
                removed,
                Cursor {
                    line: self.cursor.line,
                    col: prev,
                },
            )
        } else if self.cursor.line > 0 {
            let previous_line = self.cursor.line - 1;
            let previous_end = self.buffer.line_start_char(previous_line)
                + self.buffer.line_char_len(previous_line);
            let line_start = self.buffer.line_start_char(self.cursor.line);
            (
                previous_end,
                self.buffer.text_range(previous_end, line_start),
                Cursor {
                    line: previous_line,
                    col: self.buffer.line_char_len(previous_line),
                },
            )
        } else {
            return;
        };

        self.buffer.remove(at, at + removed.chars().count());
        self.cursor = after;
        self.record(at, removed, String::new(), before, after, Group::Backspace);
        self.goal = None;
        self.ensure_visible();
        self.dirty = true;
    }

    fn delete(&mut self) {
        let line_length = self.buffer.line_char_len(self.cursor.line);
        let (at, removed) = if self.cursor.col < line_length {
            let line = self.buffer.line_str(self.cursor.line);
            let next = text::next_grapheme(&line, self.cursor.col);
            (
                self.buffer.char_index(self.cursor.line, self.cursor.col),
                text::slice_chars(&line, self.cursor.col, next),
            )
        } else if self.cursor.line + 1 < self.buffer.line_count() {
            let at = self.buffer.char_index(self.cursor.line, line_length);
            let next_start = self.buffer.line_start_char(self.cursor.line + 1);
            (at, self.buffer.text_range(at, next_start))
        } else {
            return;
        };

        self.buffer.remove(at, at + removed.chars().count());
        let cursor = self.cursor;
        self.record(at, removed, String::new(), cursor, cursor, Group::Delete);
        self.ensure_visible();
        self.dirty = true;
    }

    fn current_indent(&self) -> String {
        self.buffer
            .line_str(self.cursor.line)
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect()
    }

    fn save(&mut self) {
        if self.buffer.path().is_none() {
            self.set_message("Save As arrives with the palette in phase 2");
            return;
        }
        match self.buffer.save_in_place() {
            Ok(()) => {
                self.history.mark_saved();
                self.buffer.set_modified(false);
                self.set_message("Saved");
            }
            Err(error) => self.set_message(format!("Cannot save: {error}")),
        }
    }

    fn undo(&mut self) {
        match self.history.undo(&mut self.buffer) {
            Some(cursor) => {
                self.cursor = cursor;
                self.buffer.set_modified(self.history.is_modified());
                self.rebuild_wrap();
                self.ensure_visible();
                self.set_message("Undo");
            }
            None => self.set_message("Nothing to undo"),
        }
        self.dirty = true;
    }

    fn redo(&mut self) {
        match self.history.redo(&mut self.buffer) {
            Some(cursor) => {
                self.cursor = cursor;
                self.buffer.set_modified(self.history.is_modified());
                self.rebuild_wrap();
                self.ensure_visible();
                self.set_message("Redo");
            }
            None => self.set_message("Nothing to redo"),
        }
        self.dirty = true;
    }

    fn move_rows(&mut self, rows: usize, up: bool) {
        self.ensure_wrap();
        let (row, visual) = self.wrap.cursor_at(&self.buffer, self.cursor);
        let goal = self.goal.unwrap_or(visual);
        let last = self.wrap.total_rows().saturating_sub(1);
        let target = if up {
            row.saturating_sub(rows)
        } else {
            row.saturating_add(rows).min(last)
        };
        let (line, col) = self.wrap.pos_at(&self.buffer, target, goal);
        self.cursor.line = line;
        self.cursor.col = col;
        self.goal = Some(goal);
        self.ensure_visible();
    }

    /// Number of character columns available to text.
    pub fn text_width(&self) -> usize {
        usize::from(self.width.saturating_sub(self.gutter_width())).max(1)
    }

    /// Number of rows the editor can show, with the status line removed.
    pub fn editor_rows(&self) -> usize {
        usize::from(self.height.saturating_sub(1)).max(1)
    }

    pub fn gutter_width(&self) -> u16 {
        let digits = self.buffer.line_count().max(1).to_string().len();
        u16::try_from(digits + 1).unwrap_or(u16::MAX)
    }

    pub fn rebuild_wrap(&mut self) {
        self.wrap = WrapMap::build(&self.buffer, self.text_width(), TAB_WIDTH);
    }

    fn ensure_wrap(&mut self) {
        let width = self.text_width();
        if self.wrap.width() != width
            || self.wrap.buffer_id() != self.buffer.id()
            || self.wrap.version() != self.buffer.version()
        {
            self.rebuild_wrap();
        }
    }

    pub fn ensure_visible(&mut self) {
        self.ensure_wrap();
        let (row, _) = self.wrap.cursor_at(&self.buffer, self.cursor);
        let rows = self.editor_rows();
        let margin = 4.min(rows.saturating_sub(1) / 2);

        if row < self.scroll + margin {
            self.scroll = row.saturating_sub(margin);
        } else if row + margin >= self.scroll + rows {
            self.scroll = row + margin + 1 - rows;
        }

        let max_scroll = self.wrap.total_rows().saturating_sub(rows);
        self.scroll = self.scroll.min(max_scroll);
    }

    pub fn cursor_row_col(&self) -> (usize, usize) {
        self.wrap.cursor_at(&self.buffer, self.cursor)
    }

    pub fn position_percent(&self) -> u16 {
        let total = self.wrap.total_rows();
        if total <= 1 {
            return 100;
        }
        let (row, _) = self.cursor_row_col();
        u16::try_from(row * 100 / (total - 1)).unwrap_or(100)
    }

    pub fn set_message(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), Instant::now() + MESSAGE_TIME));
    }

    pub fn message(&self) -> Option<&str> {
        match &self.message {
            Some((text, until)) if *until > Instant::now() => Some(text),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::with_size(None, 100, 30)
    }

    fn paper() -> App {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        App::with_size(Some(path), 100, 30)
    }

    #[test]
    fn ctrl_q_stops_the_app() {
        let mut app = app();
        app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(!app.running);
    }

    #[test]
    fn unbound_keys_leave_the_app_running() {
        let mut app = app();
        app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(app.running);
    }

    #[test]
    fn redraw_marks_the_frame_dirty() {
        let mut app = app();
        app.dirty = false;
        app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL));
        assert!(app.dirty);
    }

    #[test]
    fn opens_a_file_and_puts_the_cursor_at_the_top() {
        let app = paper();
        assert_eq!(app.cursor, Cursor::new());
        assert!(app.buffer.line_count() > 10);
        assert_eq!(app.buffer.display_name(), "paper.tex");
    }

    #[test]
    fn down_moves_a_visual_row_and_keeps_the_goal_column() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta\nab\ngamma delta");
        app.rebuild_wrap();
        app.cursor.col = 10;
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.cursor.line, 1);
        assert_eq!(app.cursor.col, 2);
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.cursor.line, 2);
        assert_eq!(app.cursor.col, 10);
    }

    #[test]
    fn movement_stays_inside_the_buffer() {
        let mut app = app();
        app.buffer = Buffer::from_text("one");
        app.rebuild_wrap();
        for _ in 0..10 {
            app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
            app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        }
        assert_eq!(app.cursor.line, 0);
        assert_eq!(app.cursor.col, 3);
    }

    #[test]
    fn arabic_columns_survive_horizontal_movement() {
        let mut app = app();
        app.buffer = Buffer::from_text("سلام");
        app.rebuild_wrap();
        app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(app.cursor.col, 1);
        app.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(app.cursor.col, 4);
    }

    #[test]
    fn missing_files_report_a_message() {
        let app = App::with_size(Some(PathBuf::from("/nonexistent/muT.tex")), 80, 24);
        assert!(app.message().is_some());
    }

    #[test]
    fn typing_inserts_and_moves_the_cursor() {
        let mut app = app();
        for ch in "hello".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert_eq!(app.buffer.text(), "hello");
        assert_eq!(app.cursor.col, 5);
    }

    #[test]
    fn backspace_removes_a_whole_arabic_letter() {
        let mut app = app();
        app.buffer = Buffer::from_text("سلام");
        app.cursor = Cursor { line: 0, col: 4 };
        app.rebuild_wrap();
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.buffer.text(), "سلا");
        assert_eq!(app.cursor.col, 3);
    }

    #[test]
    fn enter_keeps_the_current_indentation() {
        let mut app = app();
        app.buffer = Buffer::from_text("  x");
        app.cursor = Cursor { line: 0, col: 3 };
        app.rebuild_wrap();
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.buffer.text(), "  x\n  ");
        assert_eq!(app.cursor, Cursor { line: 1, col: 2 });
    }

    #[test]
    fn undo_and_redo_restore_text_and_cursor() {
        let mut app = app();
        for ch in "ab".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert_eq!(app.buffer.text(), "ab");

        app.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(app.buffer.text(), "");
        assert_eq!(app.cursor, Cursor::new());

        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert_eq!(app.buffer.text(), "ab");
        assert_eq!(app.cursor.col, 2);
    }

    #[test]
    fn save_writes_the_buffer_to_disk() {
        let dir = std::env::temp_dir().join(format!("muT-app-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note.tex");
        std::fs::write(&path, "abc").unwrap();

        let mut app = App::with_size(Some(path.clone()), 80, 24);
        app.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abcd");
        assert!(!app.buffer.modified());
        assert!(!app.history.is_modified());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deletion_joins_lines() {
        let mut app = app();
        app.buffer = Buffer::from_text("one\ntwo");
        app.cursor = Cursor { line: 0, col: 3 };
        app.rebuild_wrap();
        app.handle_key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(app.buffer.text(), "onetwo");
        assert_eq!(app.cursor.line, 0);
    }

    #[test]
    fn backspace_at_line_start_joins_the_previous_line() {
        let mut app = app();
        app.buffer = Buffer::from_text("one\ntwo");
        app.cursor = Cursor { line: 1, col: 0 };
        app.rebuild_wrap();
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.buffer.text(), "onetwo");
        assert_eq!(app.cursor, Cursor { line: 0, col: 3 });
    }
}
