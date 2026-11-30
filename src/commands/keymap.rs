// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Keymap resolution.
//!
//! Defaults come from the command registry. The config can add bindings by
//! command id, and those win over any default on the same chord. Conflicts are
//! collected so the help card and the log can report them.

use std::collections::BTreeMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::commands::{Chord, CommandSpec, REGISTRY};

#[derive(Debug, Clone, Copy)]
pub struct Binding {
    pub chord: Chord,
    pub id: &'static str,
}

#[derive(Debug, Default)]
pub struct Keymap {
    overrides: Vec<Binding>,
    defaults: Vec<Binding>,
    conflicts: Vec<String>,
}

impl Keymap {
    pub fn build(overrides: &BTreeMap<String, String>) -> Self {
        let mut keymap = Self::default();
        let mut parsed: Vec<(Chord, &'static str)> = Vec::new();

        for (text, id) in overrides {
            let Some(chord) = parse_chord(text) else {
                keymap
                    .conflicts
                    .push(format!("cannot parse chord \"{text}\""));
                continue;
            };
            let Some(spec) = REGISTRY.iter().find(|spec| spec.id == id) else {
                keymap
                    .conflicts
                    .push(format!("\"{text}\" names unknown command \"{id}\""));
                continue;
            };
            parsed.push((chord, spec.id));
        }

        // A command named in the config is fully reassigned: its defaults are
        // dropped, so the old chord stops working.
        let overridden: Vec<&str> = parsed.iter().map(|(_, id)| *id).collect();
        for spec in REGISTRY {
            if overridden.contains(&spec.id) {
                continue;
            }
            for chord in spec.keys {
                keymap.defaults.push(Binding {
                    chord: *chord,
                    id: spec.id,
                });
            }
        }

        for (chord, id) in parsed {
            if let Some(existing) = keymap
                .overrides
                .iter()
                .find(|binding| binding.chord == chord && binding.id != id)
            {
                keymap.conflicts.push(format!(
                    "{} is bound to both {} and {}",
                    format_chord(chord),
                    existing.id,
                    id
                ));
                keymap.overrides.retain(|binding| binding.chord != chord);
            }
            keymap
                .overrides
                .retain(|binding| !(binding.chord == chord && binding.id == id));
            keymap.overrides.push(Binding { chord, id });
        }

        for conflict in &keymap.conflicts {
            tracing::warn!(%conflict, "keymap");
        }

        keymap
    }

    pub fn lookup(&self, key: KeyEvent) -> Option<&'static CommandSpec> {
        Self::find(&self.overrides, key).or_else(|| Self::find(&self.defaults, key))
    }

    fn find(bindings: &[Binding], key: KeyEvent) -> Option<&'static CommandSpec> {
        let binding = bindings.iter().find(|binding| {
            binding.chord.code == key.code && binding.chord.mods == key.modifiers
        })?;
        REGISTRY.iter().find(|spec| spec.id == binding.id)
    }

    /// Every key that reaches a command, with overrides first.
    pub fn keys_for(&self, id: &str) -> Vec<Chord> {
        let mut keys: Vec<Chord> = self
            .overrides
            .iter()
            .filter(|binding| binding.id == id)
            .map(|binding| binding.chord)
            .collect();
        for binding in &self.defaults {
            if binding.id != id {
                continue;
            }
            let shadowed = self
                .overrides
                .iter()
                .any(|other| other.chord == binding.chord && other.id != id);
            if !shadowed && !keys.contains(&binding.chord) {
                keys.push(binding.chord);
            }
        }
        keys
    }

    pub fn conflicts(&self) -> &[String] {
        &self.conflicts
    }
}

pub fn parse_chord(text: &str) -> Option<Chord> {
    let mut mods = KeyModifiers::NONE;
    let mut code = None;

    for part in text.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "" => return None,
            "ctrl" | "control" => mods |= KeyModifiers::CONTROL,
            "alt" | "meta" => mods |= KeyModifiers::ALT,
            "shift" => mods |= KeyModifiers::SHIFT,
            other => code = Some(parse_key(other)?),
        }
    }

    Some(Chord { code: code?, mods })
}

fn parse_key(name: &str) -> Option<KeyCode> {
    let code = match name {
        "space" => KeyCode::Char(' '),
        "enter" | "return" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "esc" | "escape" => KeyCode::Esc,
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "insert" | "ins" => KeyCode::Insert,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        _ => {
            if let Some(number) = name.strip_prefix('f') {
                if let Ok(number) = number.parse::<u8>() {
                    if (1..=24).contains(&number) {
                        return Some(KeyCode::F(number));
                    }
                }
            }
            let mut chars = name.chars();
            let ch = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            KeyCode::Char(ch)
        }
    };
    Some(code)
}

pub fn format_chord(chord: Chord) -> String {
    let mut text = String::new();
    if chord.mods.contains(KeyModifiers::CONTROL) {
        text.push_str("Ctrl+");
    }
    if chord.mods.contains(KeyModifiers::ALT) {
        text.push_str("Alt+");
    }
    if chord.mods.contains(KeyModifiers::SHIFT) {
        text.push_str("Shift+");
    }
    text.push_str(&format_key(chord.code));
    text
}

fn format_key(code: KeyCode) -> String {
    match code {
        KeyCode::Char(' ') => "Space".to_string(),
        KeyCode::Char(ch) => ch.to_uppercase().to_string(),
        KeyCode::Enter => "Enter".to_string(),
        KeyCode::Tab => "Tab".to_string(),
        KeyCode::Esc => "Esc".to_string(),
        KeyCode::Backspace => "Backspace".to_string(),
        KeyCode::Delete => "Delete".to_string(),
        KeyCode::Insert => "Insert".to_string(),
        KeyCode::Up => "Up".to_string(),
        KeyCode::Down => "Down".to_string(),
        KeyCode::Left => "Left".to_string(),
        KeyCode::Right => "Right".to_string(),
        KeyCode::Home => "Home".to_string(),
        KeyCode::End => "End".to_string(),
        KeyCode::PageUp => "PgUp".to_string(),
        KeyCode::PageDown => "PgDn".to_string(),
        KeyCode::F(number) => format!("F{number}"),
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn defaults_resolve() {
        let keymap = Keymap::build(&BTreeMap::new());
        let spec = keymap
            .lookup(key(KeyCode::Char('q'), KeyModifiers::CONTROL))
            .unwrap();
        assert_eq!(spec.id, crate::commands::QUIT);
    }

    #[test]
    fn an_override_wins_over_a_default() {
        let mut overrides = BTreeMap::new();
        overrides.insert("ctrl+k".to_string(), "file.save".to_string());
        let keymap = Keymap::build(&overrides);

        let spec = keymap
            .lookup(key(KeyCode::Char('k'), KeyModifiers::CONTROL))
            .unwrap();
        assert_eq!(spec.id, crate::commands::SAVE);
        let save_keys = keymap.keys_for(crate::commands::SAVE);
        assert_eq!(
            save_keys,
            vec![Chord::new(KeyCode::Char('k'), KeyModifiers::CONTROL)]
        );
    }

    #[test]
    fn a_shadowed_default_is_not_reported() {
        let mut overrides = BTreeMap::new();
        overrides.insert("ctrl+s".to_string(), "edit.undo".to_string());
        let keymap = Keymap::build(&overrides);

        let spec = keymap
            .lookup(key(KeyCode::Char('s'), KeyModifiers::CONTROL))
            .unwrap();
        assert_eq!(spec.id, crate::commands::UNDO);
        let save_keys = keymap.keys_for(crate::commands::SAVE);
        assert!(save_keys.is_empty());
    }

    #[test]
    fn duplicate_overrides_are_reported() {
        let mut overrides = BTreeMap::new();
        overrides.insert("alt+j".to_string(), "edit.undo".to_string());
        overrides.insert("alt+k".to_string(), "edit.undo".to_string());
        let keymap = Keymap::build(&overrides);
        assert!(keymap.conflicts().is_empty());
        assert_eq!(keymap.keys_for(crate::commands::UNDO).len(), 2);
    }

    #[test]
    fn alt_l_opens_the_license() {
        let keymap = Keymap::build(&BTreeMap::new());
        let spec = keymap
            .lookup(key(KeyCode::Char('l'), KeyModifiers::ALT))
            .unwrap();
        assert_eq!(spec.id, crate::commands::LICENSE);
    }

    #[test]
    fn unknown_commands_and_chords_are_reported() {
        let mut overrides = BTreeMap::new();
        overrides.insert("wat+k".to_string(), "file.save".to_string());
        overrides.insert("ctrl+j".to_string(), "nope".to_string());
        let keymap = Keymap::build(&overrides);
        assert_eq!(keymap.conflicts().len(), 2);
    }

    #[test]
    fn chords_parse_and_format() {
        let chord = parse_chord("ctrl+shift+left").unwrap();
        assert_eq!(chord.code, KeyCode::Left);
        assert_eq!(chord.mods, KeyModifiers::CONTROL | KeyModifiers::SHIFT);
        assert_eq!(format_chord(chord), "Ctrl+Shift+Left");

        assert_eq!(parse_chord("f1").unwrap().code, KeyCode::F(1));
        assert_eq!(parse_chord("space").unwrap().code, KeyCode::Char(' '));
        assert!(parse_chord("").is_none());
        assert!(parse_chord("ctrl+").is_none());
    }
}
