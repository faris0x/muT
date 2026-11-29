// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Command registry.
//!
//! Every action in muT is declared once here. Dispatch, the palette, the help
//! table and the status hints all read from this table, so a key can never
//! exist without a name, and a name can never exist without a key.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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
    File,
    Edit,
    View,
    Build,
    Navigate,
}

#[derive(Debug)]
pub struct CommandSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub category: Category,
    pub keys: &'static [Chord],
}

pub const QUIT: &str = "app.quit";
pub const REDRAW: &str = "app.redraw";
pub const SAVE: &str = "file.save";
pub const UNDO: &str = "edit.undo";
pub const REDO: &str = "edit.redo";

pub static REGISTRY: &[CommandSpec] = &[
    CommandSpec {
        id: QUIT,
        title: "Quit",
        category: Category::App,
        keys: &[Chord::new(KeyCode::Char('q'), KeyModifiers::CONTROL)],
    },
    CommandSpec {
        id: SAVE,
        title: "Save",
        category: Category::File,
        keys: &[Chord::new(KeyCode::Char('s'), KeyModifiers::CONTROL)],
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
        id: REDRAW,
        title: "Redraw",
        category: Category::View,
        keys: &[Chord::new(KeyCode::Char('l'), KeyModifiers::CONTROL)],
    },
];

/// Resolve a key press to a command. Later phases add mode-aware resolution.
pub fn lookup(key: KeyEvent) -> Option<&'static CommandSpec> {
    REGISTRY.iter().find(|spec| {
        spec.keys
            .iter()
            .any(|chord| chord.code == key.code && chord.mods == key.modifiers)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_q_resolves_to_quit() {
        let key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
        let spec = lookup(key).expect("ctrl+q is bound");
        assert_eq!(spec.id, QUIT);
    }

    #[test]
    fn unbound_key_resolves_to_nothing() {
        let key = KeyEvent::new(KeyCode::Char('z'), KeyModifiers::ALT);
        assert!(lookup(key).is_none());
    }
}
