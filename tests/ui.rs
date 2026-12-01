// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use r#mut::app::{App, Focus, InspectorTab};
use r#mut::config::Config;
use r#mut::doc::buffer::Buffer;
use r#mut::tex::{Problem, Severity};
use r#mut::ui;
use r#mut::ui::theme;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(ch: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL)
}

fn render(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("test backend");
    terminal
        .draw(|frame| ui::render(app, frame))
        .expect("render");
    terminal.backend().buffer().clone()
}

fn text(buffer: &ratatui::buffer::Buffer) -> String {
    buffer
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

#[test]
fn frame_and_status_are_drawn() {
    let app = App::with_size(None, 80, 24);
    let buffer = render(&app, 80, 24);
    let text = text(&buffer);
    assert!(text.contains('┌'));
    assert!(text.contains("μT 2.0.0"));
    assert!(text.contains("Ctrl+Q"));
}

#[test]
fn palette_card_lists_commands_with_keys() {
    let mut app = App::with_size(None, 90, 24);
    app.handle_key(ctrl('p'));
    let buffer = render(&app, 90, 24);
    let text = text(&buffer);
    assert!(text.contains("Command"));
    assert!(text.contains("Save"));
    assert!(text.contains("Ctrl+S"));
    assert!(text.contains("Enter run"));
}

#[test]
fn palette_filters_while_typing() {
    let mut app = App::with_size(None, 90, 24);
    app.handle_key(ctrl('p'));
    for ch in "keyb".chars() {
        app.handle_key(key(KeyCode::Char(ch)));
    }
    let buffer = render(&app, 90, 24);
    let text = text(&buffer);
    assert!(text.contains("Keybindings"));
    assert!(!text.contains("Undo"));
}

#[test]
fn help_card_is_generated_from_the_registry() {
    let mut app = App::with_size(None, 100, 30);
    app.handle_key(key(KeyCode::F(1)));
    let buffer = render(&app, 100, 30);
    let text = text(&buffer);
    assert!(text.contains("Keybindings"));
    assert!(text.contains("Quit"));
    assert!(text.contains("Ctrl+Q"));
    assert!(text.contains("Application"));
}

#[test]
fn overlays_dim_the_backdrop() {
    let mut app = App::with_size(None, 80, 24);
    let before = render(&app, 80, 24);
    let original = before[(1, 1)].fg;

    app.handle_key(ctrl('p'));
    let after = render(&app, 80, 24);
    assert_ne!(after[(1, 1)].fg, original);
}

#[test]
fn cards_survive_a_narrow_terminal() {
    let mut app = App::with_size(None, 42, 10);
    app.handle_key(ctrl('p'));
    let buffer = render(&app, 42, 10);
    assert!(text(&buffer).contains("Command"));
    app.handle_key(key(KeyCode::Esc));

    app.handle_key(key(KeyCode::F(1)));
    let buffer = render(&app, 42, 10);
    assert!(text(&buffer).contains("Keybindings"));
}

#[test]
fn the_paper_theme_paints_the_surface() {
    let config: Config = toml::from_str(
        r"
        [theme]
        name = 'paper'
        ",
    )
    .unwrap();
    let app = App::with_config(None, 80, 24, config);
    let buffer = render(&app, 80, 24);
    assert_eq!(buffer[(5, 3)].bg, theme::paper().bg);
}

#[test]
fn inspector_lists_problems() {
    let mut app = App::with_size(None, 120, 24);
    app.problems = vec![Problem {
        line: 4,
        severity: Severity::Error,
        message: "Undefined control sequence".to_string(),
        path: None,
    }];
    app.inspector.open = true;
    app.inspector.tab = InspectorTab::Problems;
    app.focus = Focus::Inspector;
    app.rebuild_wrap();

    let buffer = render(&app, 120, 24);
    let text = text(&buffer);
    assert!(text.contains("Prob 1"));
    assert!(text.contains("Undefined control"));
    assert!(text.contains("Enter jump"));
}

#[test]
fn inspector_shows_the_log_tail() {
    let mut app = App::with_size(None, 120, 24);
    app.build_log = vec![
        "first line".to_string(),
        "second line".to_string(),
        "! error line".to_string(),
    ];
    app.inspector.open = true;
    app.inspector.tab = InspectorTab::Log;
    app.rebuild_wrap();

    let text = text(&render(&app, 120, 24));
    assert!(text.contains("second line"));
    assert!(text.contains("! error line"));
    assert!(text.contains("Log"));
}

#[test]
fn preview_tab_explains_it_has_nothing_yet() {
    let mut app = App::with_size(None, 120, 30);
    app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::ALT));
    let text = text(&render(&app, 120, 30));
    assert!(text.contains("No preview yet"));
}

fn copy_project(name: &str) -> PathBuf {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/project");
    let root = std::env::temp_dir().join(format!(
        "mut-ui-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&root);
    copy(&source, &root);
    std::fs::write(root.join("sections/03-orphan.tex"), "Nobody includes me.\n").unwrap();
    root
}

#[test]
fn project_issues_reach_problems_with_their_file() {
    let root = copy_project("issues");
    let app = App::with_config(Some(root.join("main.tex")), 120, 24, Config::default());
    let issue = app
        .problems
        .iter()
        .find(|problem| problem.message.starts_with("include.orphan"))
        .expect("orphan issue");
    assert!(issue
        .path
        .as_ref()
        .is_some_and(|path| path.ends_with("03-orphan.tex")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn enter_opens_the_file_a_project_issue_names() {
    let root = copy_project("jump");
    let mut app = App::with_config(Some(root.join("main.tex")), 120, 24, Config::default());
    app.setup = None;
    let index = app
        .problems
        .iter()
        .position(|problem| problem.message.starts_with("include.orphan"))
        .expect("orphan issue");
    app.inspector.open = true;
    app.inspector.tab = InspectorTab::Problems;
    app.inspector.selected = index;
    app.focus = Focus::Inspector;
    app.handle_key(key(KeyCode::Enter));
    assert!(app
        .buffer
        .path()
        .is_some_and(|path| path.ends_with("03-orphan.tex")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_setup_card_is_shown_once_and_can_be_dismissed() {
    let root = copy_project("setup");
    let mut app = App::with_config(Some(root.join("main.tex")), 120, 24, Config::default());
    assert!(app.setup.is_some());
    app.handle_key(key(KeyCode::Esc));
    assert!(app.setup.is_none());
    app.handle_key(ctrl('s'));
    assert!(app.setup.is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_git_tab_shows_the_branch_and_changes() {
    let mut app = App::with_size(None, 120, 24);
    app.setup = None;
    app.inspector.open = true;
    app.inspector.tab = InspectorTab::Git;
    app.git_status = Some(r#mut::git::Status {
        repo: PathBuf::from("/repo"),
        branch: "main".to_string(),
        ahead: 1,
        behind: 2,
        files: vec![r#mut::git::FileStatus {
            path: PathBuf::from("/repo/paper.tex"),
            index: 'M',
            worktree: '.',
        }],
    });

    let text = text(&render(&app, 120, 24));
    assert!(text.contains("main"));
    assert!(text.contains("+1 -2"));
    assert!(text.contains("1 staged"));
    assert!(text.contains("paper.tex"));
}

#[test]
fn the_about_page_shows_the_identity() {
    let mut app = App::with_size(None, 120, 40);
    app.setup = None;
    app.focus = Focus::Editor;
    app.handle_key(key(KeyCode::Esc));

    let text = text(&render(&app, 120, 40));
    assert!(text.contains("μT"));
    assert!(text.contains("Made with <3"));
    assert!(text.contains("AGPL-3.0 only"));
    assert!(text.contains("Copyright © 2026"));
}

#[test]
fn arabic_is_shaped_and_reordered_in_the_editor() {
    let mut app = App::with_size(None, 80, 24);
    app.setup = None;
    app.buffer = Buffer::from_text("مرحبا بالعالم");
    app.rebuild_wrap();

    let buffer = render(&app, 80, 24);
    let text = text(&buffer);
    for y in 0..4 {
        let row: String = (0..40).map(|x| buffer[(x, y)].symbol()).collect();
        println!("row {y}: {row:?}");
    }
    assert!(text.chars().any(|ch| matches!(ch, '\u{FE70}'..='\u{FEFF}')));
    assert!(text.contains(' '));
}

#[test]
fn completion_popup_lists_commands_and_descriptions() {
    let mut app = App::with_size(None, 90, 24);
    for ch in "\\sec".chars() {
        app.handle_key(key(KeyCode::Char(ch)));
    }
    let buffer = render(&app, 90, 24);
    let text = text(&buffer);
    assert!(text.contains("commands"));
    assert!(text.contains("\\section"));
    assert!(text.contains("section heading"));
    assert!(text.contains("tion{}"));
}

#[test]
fn completion_popup_marks_the_rich_environment() {
    let mut app = App::with_size(None, 90, 24);
    for ch in "\\begin{fig".chars() {
        app.handle_key(key(KeyCode::Char(ch)));
    }
    let buffer = render(&app, 90, 24);
    let text = text(&buffer);
    assert!(text.contains("environments"));
    assert!(text.contains("figure *"));
    assert!(text.contains("with a skeleton"));
}

#[test]
fn settings_editor_shows_suggestion_toggles() {
    let mut app = App::with_size(None, 90, 30);
    app.handle_key(key(KeyCode::Esc));
    app.handle_key(key(KeyCode::Tab));
    let buffer = render(&app, 90, 30);
    let text = text(&buffer);
    assert!(text.contains("Suggestions"));
    assert!(text.contains("Ghost text"));
    assert!(text.contains("on"));
}

#[test]
fn file_dialog_shows_the_directory_and_name() {
    let mut app = App::with_size(None, 90, 30);
    app.handle_key(ctrl('s'));
    let buffer = render(&app, 90, 30);
    let text = text(&buffer);
    assert!(text.contains("Save as"));
    assert!(text.contains("save as: untitled.tex"));
    assert!(text.contains("Enter save"));
}

#[test]
fn buffer_picker_lists_open_buffers() {
    let mut app = App::with_size(None, 90, 30);
    app.handle_key(ctrl('n'));
    app.handle_key(ctrl('p'));
    for ch in "switch buffer".chars() {
        app.handle_key(key(KeyCode::Char(ch)));
    }
    app.handle_key(key(KeyCode::Enter));
    let buffer = render(&app, 90, 30);
    let text = text(&buffer);
    assert!(text.contains("Buffers"));
    assert!(text.contains("untitled"));
    assert!(text.contains("Enter switch"));
}

#[test]
fn dirty_close_card_offers_save_discard_and_cancel() {
    let mut app = App::with_size(None, 90, 30);
    app.handle_key(key(KeyCode::Char('x')));
    app.handle_key(ctrl('w'));
    let buffer = render(&app, 90, 30);
    let text = text(&buffer);
    assert!(text.contains("Unsaved changes"));
    assert!(text.contains("Discard"));
    assert!(text.contains("Cancel"));
}

#[test]
fn settings_describes_the_hovered_field() {
    let mut app = App::with_size(None, 100, 30);
    app.handle_key(key(KeyCode::Esc));
    app.handle_key(key(KeyCode::Tab));
    let buffer = render(&app, 100, 30);
    let text = text(&buffer);
    assert!(text.contains("Spaces inserted by Tab"));
    assert!(text.contains("↑/↓ field"));
}

#[test]
fn about_shows_the_github_link() {
    let mut app = App::with_size(None, 100, 30);
    app.handle_key(key(KeyCode::Esc));
    let buffer = render(&app, 100, 30);
    let text = text(&buffer);
    assert!(text.contains("github.com/faris0x/muT"));
    assert!(text.contains("g GitHub"));
}
