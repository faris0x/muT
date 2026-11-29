// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! User configuration. Unknown keys are ignored and bad values fall back to
//! defaults, so a typo can never stop the editor from starting.

pub mod paths;

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::commands::Keymap;

const DEFAULT_CONFIG: &str = r#"[theme]
name = "frost"
syntax = "base16-ocean.dark"

[editor]
tab_width = 4
scrolloff = 4

[keys]
# Rebind anything by command id, for example:
# "ctrl+q" = "file.save"
"#;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeConfig,
    pub editor: EditorConfig,
    pub keys: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub name: String,
    pub syntax: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    pub tab_width: usize,
    pub scrolloff: usize,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: "frost".to_string(),
            syntax: "base16-ocean.dark".to_string(),
        }
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            tab_width: 4,
            scrolloff: 4,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let path = paths::config_file();
        if !path.exists() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, DEFAULT_CONFIG);
        }

        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match toml::from_str::<Self>(&text) {
            Ok(config) => config.sanitized(),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "config parse failed");
                Self::default()
            }
        }
    }

    fn sanitized(mut self) -> Self {
        self.editor.tab_width = self.editor.tab_width.clamp(1, 16);
        self.editor.scrolloff = self.editor.scrolloff.min(20);
        if !crate::ui::theme::exists(&self.theme.name) {
            tracing::warn!(theme = %self.theme.name, "unknown theme, using frost");
            self.theme.name = "frost".to_string();
        }
        self
    }

    pub fn keymap(&self) -> Keymap {
        Keymap::build(&self.keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert_eq!(config.theme.name, "frost");
        assert_eq!(config.editor.tab_width, 4);
        assert!(config.keys.is_empty());
    }

    #[test]
    fn values_are_clamped() {
        let config = toml::from_str::<Config>(
            r#"
            [editor]
            tab_width = 99
            scrolloff = 99

            [theme]
            name = "nope"
            "#,
        )
        .unwrap()
        .sanitized();

        assert_eq!(config.editor.tab_width, 16);
        assert_eq!(config.editor.scrolloff, 20);
        assert_eq!(config.theme.name, "frost");
    }

    #[test]
    fn keys_parse_into_a_keymap() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let config = toml::from_str::<Config>(
            r#"
            [keys]
            "ctrl+alt+k" = "file.save"
            "#,
        )
        .unwrap();
        let keymap = config.keymap();
        let key = KeyEvent::new(
            KeyCode::Char('k'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        );
        assert_eq!(keymap.lookup(key).map(|spec| spec.id), Some("file.save"));
    }
}
