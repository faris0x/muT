// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Application shell: state, event loop and key dispatch.

use std::path::PathBuf;
use std::time::Duration;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyEvent, KeyEventKind};

use crate::commands;
use crate::term;
use crate::ui;

const POLL_TIMEOUT: Duration = Duration::from_millis(50);

pub struct App {
    pub running: bool,
    pub dirty: bool,
    pub target: Option<PathBuf>,
    pub log_path: PathBuf,
}

impl App {
    pub fn new(target: Option<PathBuf>, log_path: PathBuf) -> Self {
        Self {
            running: true,
            dirty: true,
            target,
            log_path,
        }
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
                    Event::Resize(_, _) => self.dirty = true,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        let Some(spec) = commands::lookup(key) else {
            tracing::debug!(?key, "unbound key");
            return;
        };
        tracing::debug!(command = spec.id, "dispatch");
        match spec.id {
            commands::QUIT => self.running = false,
            commands::REDRAW => self.dirty = true,
            _ => {}
        }
        self.dirty = true;
    }

    /// Label for the workspace line in the welcome area.
    pub fn target_label(&self) -> String {
        match &self.target {
            Some(path) => path.display().to_string(),
            None => "no workspace".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn app() -> App {
        App::new(None, PathBuf::from("/tmp/muT-test.log"))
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
}
