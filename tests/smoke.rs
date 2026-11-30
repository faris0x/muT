// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use r#mut::app::App;
use r#mut::ui;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn paper_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex")
}

fn render_to_text(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("test backend");
    terminal
        .draw(|frame| ui::render(app, frame))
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
fn opens_the_paper_and_shows_its_text() {
    let mut app = App::with_size(Some(paper_path()), 100, 30);
    app.setup = None;
    let text = render_to_text(&app, 100, 30);
    assert!(text.contains("Incremental Typesetting"));
    assert!(text.contains("paper.tex"));
    assert!(text.contains("Ln 1:1"));
}

#[test]
fn renders_at_a_narrow_size() {
    let app = App::with_size(Some(paper_path()), 40, 12);
    let text = render_to_text(&app, 40, 12);
    assert!(text.contains("paper.tex"));
}

#[test]
fn scrolling_moves_the_view() {
    let mut app = App::with_size(Some(paper_path()), 80, 12);
    app.setup = None;
    for _ in 0..20 {
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    }
    assert!(app.cursor.line > 0);
    assert!(app.scroll > 0);
    let text = render_to_text(&app, 80, 12);
    assert!(!text.is_empty());
}

#[test]
fn ctrl_q_quits() {
    let mut app = App::with_size(None, 80, 24);
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
    assert!(!app.running);
}
