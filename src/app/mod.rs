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
            width,
            height,
            goal: None,
            message,
        };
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
                _ => {}
            }
            self.dirty = true;
            return;
        }

        if key.modifiers != KeyModifiers::NONE {
            return;
        }

        match key.code {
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
}
