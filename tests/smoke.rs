// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mu_t::app::App;
use mu_t::ui;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn render_to_text(width: u16, height: u16) -> String {
    let app = App::new(
        Some(PathBuf::from("testdata/paper/paper.tex")),
        PathBuf::from("/tmp/muT-test.log"),
    );
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("test backend");
    terminal
        .draw(|frame| ui::render(&app, frame))
        .expect("render");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

#[test]
fn shell_renders_the_welcome_area_and_status() {
    let text = render_to_text(100, 30);
    assert!(text.contains("A terminal LaTeX studio"));
    assert!(text.contains("testdata/paper/paper.tex"));
    assert!(text.contains("Ctrl+Q"));
}

#[test]
fn shell_renders_at_a_narrow_size() {
    let text = render_to_text(40, 12);
    assert!(text.contains("muT"));
}

#[test]
fn ctrl_q_quits() {
    let mut app = App::new(None, PathBuf::from("/tmp/muT-test.log"));
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
    assert!(!app.running);
}
