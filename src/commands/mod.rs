// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Command registry.
//!
//! Every action in μT is declared once here. Dispatch, the palette, the help
//! table and the status hints all read from this table, so a key can never
//! exist without a name, and a name can never exist without a key.

pub mod keymap;

pub use keymap::Keymap;

use crossterm::event::{KeyCode, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

impl Chord {
    pub const fn new(code: KeyCode, mods: KeyModifiers) -> Self {
        Self { code, mods }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    App,
    Help,
    File,
    Edit,
    View,
    Build,
    Navigate,
    Select,
}

#[derive(Debug)]
pub struct CommandSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub category: Category,
    pub keys: &'static [Chord],
}

pub const QUIT: &str = "app.quit";
pub const PALETTE: &str = "app.palette";
pub const HELP: &str = "app.help";
pub const LICENSE: &str = "app.license";
pub const RESET_KEYS: &str = "app.reset_keys";
pub const REDRAW: &str = "app.redraw";
pub const BUILD: &str = "build.run";
pub const TOGGLE_INSPECTOR: &str = "view.toggle_inspector";
pub const FOCUS_EDITOR: &str = "view.focus_editor";
pub const FOCUS_INSPECTOR: &str = "view.focus_inspector";
pub const INSPECTOR_PROBLEMS: &str = "view.inspector_problems";
pub const INSPECTOR_LOG: &str = "view.inspector_log";
pub const INSPECTOR_PREVIEW: &str = "view.inspector_preview";
pub const INSPECTOR_FILES: &str = "view.inspector_files";
pub const INSPECTOR_OUTLINE: &str = "view.inspector_outline";
pub const INSPECTOR_GIT: &str = "view.inspector_git";
pub const NEW: &str = "file.new";
pub const CLOSE: &str = "file.close";
pub const SAVE: &str = "file.save";
pub const SAVE_AS: &str = "file.save_as";
pub const OPEN: &str = "file.open";
pub const BUFFER_NEXT: &str = "buffer.next";
pub const BUFFER_PREVIOUS: &str = "buffer.previous";
pub const BUFFER_LIST: &str = "buffer.list";
pub const FILE_RELOAD: &str = "file.reload";
pub const UNDO: &str = "edit.undo";
pub const REDO: &str = "edit.redo";
pub const SELECT_ALL: &str = "edit.select_all";
pub const COPY: &str = "edit.copy";
pub const CUT: &str = "edit.cut";
pub const PASTE: &str = "edit.paste";
pub const FIND: &str = "edit.find";
pub const FIND_NEXT: &str = "edit.find_next";
pub const FIND_PREVIOUS: &str = "edit.find_previous";
pub const REPLACE: &str = "edit.replace";
pub const NEWLINE: &str = "edit.newline";
pub const TAB: &str = "edit.tab";
pub const BACKSPACE: &str = "edit.backspace";
pub const DELETE: &str = "edit.delete";

pub const MOVE_LEFT: &str = "move.left";
pub const MOVE_RIGHT: &str = "move.right";
pub const MOVE_UP: &str = "move.up";
pub const MOVE_DOWN: &str = "move.down";
pub const MOVE_PAGE_UP: &str = "move.page_up";
pub const MOVE_PAGE_DOWN: &str = "move.page_down";
pub const MOVE_HOME: &str = "move.home";
pub const MOVE_END: &str = "move.end";
pub const MOVE_DOC_START: &str = "move.doc_start";
pub const MOVE_DOC_END: &str = "move.doc_end";

pub const SELECT_LEFT: &str = "select.left";
pub const SELECT_RIGHT: &str = "select.right";
pub const SELECT_UP: &str = "select.up";
pub const SELECT_DOWN: &str = "select.down";
pub const SELECT_PAGE_UP: &str = "select.page_up";
pub const SELECT_PAGE_DOWN: &str = "select.page_down";
pub const SELECT_HOME: &str = "select.home";
pub const SELECT_END: &str = "select.end";
pub const SELECT_DOC_START: &str = "select.doc_start";
pub const SELECT_DOC_END: &str = "select.doc_end";

pub static REGISTRY: &[CommandSpec] = &[
    CommandSpec {
        id: QUIT,
        title: "Quit",
        category: Category::App,
        keys: &[Chord::new(KeyCode::Char('q'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: PALETTE,
        title: "Command palette",
        category: Category::App,
        keys: &[Chord::new(KeyCode::Char('p'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: HELP,
        title: "Keybindings",
        category: Category::Help,
        keys: &[Chord::new(KeyCode::F(1), KeyModifiers::NONE)],
    },
    CommandSpec {
        id: LICENSE,
        title: "License",
        category: Category::App,
        keys: &[Chord::new(KeyCode::Char('l'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: RESET_KEYS,
        title: "Reset keybindings",
        category: Category::App,
        keys: &[Chord::new(
            KeyCode::Char('r'),
            KeyModifiers::CONTROL.union(KeyModifiers::ALT),
        )],
    },
    CommandSpec {
        id: BUILD,
        title: "Build",
        category: Category::Build,
        keys: &[Chord::new(KeyCode::Char('b'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: NEW,
        title: "New buffer",
        category: Category::File,
        keys: &[Chord::new(KeyCode::Char('n'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: CLOSE,
        title: "Close buffer",
        category: Category::File,
        keys: &[Chord::new(KeyCode::Char('w'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: SAVE,
        title: "Save",
        category: Category::File,
        keys: &[Chord::new(KeyCode::Char('s'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: SAVE_AS,
        title: "Save as",
        category: Category::File,
        keys: &[
            Chord::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL.union(KeyModifiers::SHIFT),
            ),
            Chord::new(KeyCode::Char('S'), KeyModifiers::CONTROL),
        ],
    },
    CommandSpec {
        id: OPEN,
        title: "Open file",
        category: Category::File,
        keys: &[Chord::new(KeyCode::Char('o'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: BUFFER_NEXT,
        title: "Next buffer",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Tab, KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: BUFFER_PREVIOUS,
        title: "Previous buffer",
        category: Category::View,
        keys: &[Chord::new(
            KeyCode::Tab,
            KeyModifiers::CONTROL.union(KeyModifiers::SHIFT),
        )],
    },
    CommandSpec {
        id: BUFFER_LIST,
        title: "Switch buffer",
        category: Category::View,
        keys: &[],
    },
    CommandSpec {
        id: TOGGLE_INSPECTOR,
        title: "Toggle inspector",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char(' '), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: FOCUS_EDITOR,
        title: "Focus editor",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('1'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: FOCUS_INSPECTOR,
        title: "Focus inspector",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('2'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: INSPECTOR_PROBLEMS,
        title: "Inspector: problems",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('1'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: INSPECTOR_LOG,
        title: "Inspector: log",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('2'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: INSPECTOR_PREVIEW,
        title: "Inspector: preview",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('3'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: INSPECTOR_FILES,
        title: "Inspector: files",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('4'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: INSPECTOR_OUTLINE,
        title: "Inspector: outline",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('5'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: INSPECTOR_GIT,
        title: "Inspector: git",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('6'), KeyModifiers::ALT)],
    },
    CommandSpec {
        id: REDRAW,
        title: "Redraw screen",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('l'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: FILE_RELOAD,
        title: "Reload from disk",
        category: Category::File,
        keys: &[],
    },
    CommandSpec {
        id: UNDO,
        title: "Undo",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('z'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: REDO,
        title: "Redo",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('y'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: SELECT_ALL,
        title: "Select all",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('a'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: COPY,
        title: "Copy",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('c'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: CUT,
        title: "Cut",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('x'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: PASTE,
        title: "Paste",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('v'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: FIND,
        title: "Find",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('f'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: FIND_NEXT,
        title: "Find next",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::F(3), KeyModifiers::NONE)],
    },
    CommandSpec {
        id: FIND_PREVIOUS,
        title: "Find previous",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::F(3), KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: REPLACE,
        title: "Replace",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Char('r'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: NEWLINE,
        title: "New line",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Enter, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: TAB,
        title: "Indent or accept completion",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Tab, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: BACKSPACE,
        title: "Backspace",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Backspace, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: DELETE,
        title: "Delete",
        category: Category::Edit,
        keys: &[Chord::new(KeyCode::Delete, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_LEFT,
        title: "Move left",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::Left, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_RIGHT,
        title: "Move right",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::Right, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_UP,
        title: "Move up",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::Up, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_DOWN,
        title: "Move down",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::Down, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_PAGE_UP,
        title: "Page up",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::PageUp, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_PAGE_DOWN,
        title: "Page down",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::PageDown, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_HOME,
        title: "Line start",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::Home, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_END,
        title: "Line end",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::End, KeyModifiers::NONE)],
    },
    CommandSpec {
        id: MOVE_DOC_START,
        title: "Document start",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::Home, KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: MOVE_DOC_END,
        title: "Document end",
        category: Category::Navigate,
        keys: &[Chord::new(KeyCode::End, KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: SELECT_LEFT,
        title: "Extend left",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::Left, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_RIGHT,
        title: "Extend right",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::Right, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_UP,
        title: "Extend up",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::Up, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_DOWN,
        title: "Extend down",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::Down, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_PAGE_UP,
        title: "Extend page up",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::PageUp, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_PAGE_DOWN,
        title: "Extend page down",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::PageDown, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_HOME,
        title: "Extend to line start",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::Home, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_END,
        title: "Extend to line end",
        category: Category::Select,
        keys: &[Chord::new(KeyCode::End, KeyModifiers::SHIFT)],
    },
    CommandSpec {
        id: SELECT_DOC_START,
        title: "Extend to document start",
        category: Category::Select,
        keys: &[Chord::new(
            KeyCode::Home,
            KeyModifiers::CONTROL.union(KeyModifiers::ALT),
        )],
    },
    CommandSpec {
        id: SELECT_DOC_END,
        title: "Extend to document end",
        category: Category::Select,
        keys: &[Chord::new(
            KeyCode::End,
            KeyModifiers::CONTROL.union(KeyModifiers::ALT),
        )],
    },
];
