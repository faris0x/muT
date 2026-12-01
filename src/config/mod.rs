// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! User configuration. Unknown keys are ignored and bad values fall back to
//! defaults, so a typo can never stop the editor from starting.

pub mod paths;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::commands::Keymap;

const DEFAULT_CONFIG: &str = r#"[theme]
name = "frost"

[editor]
tab_width = 4
scrolloff = 4
suggestions = true
ghost_text = true
auto_save = true
auto_save_ms = 1500
recovery = true

[build]
auto = true
delay_ms = 250

[keys]
# Rebind anything by command id, for example:
# "ctrl+q" = "file.save"
"#;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeConfig,
    pub editor: EditorConfig,
    pub build: BuildConfig,
    pub keys: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct EditorConfig {
    pub tab_width: usize,
    pub scrolloff: usize,
    /// Show the completion popup while typing.
    pub suggestions: bool,
    /// Show the dim suffix after the cursor.
    pub ghost_text: bool,
    /// Save path-backed buffers after a pause.
    pub auto_save: bool,
    /// Quiet time before an automatic save, in milliseconds.
    pub auto_save_ms: u64,
    /// Write crash snapshots to the cache.
    pub recovery: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct BuildConfig {
    /// Rebuild shortly after an edit, without waiting for Ctrl+B.
    pub auto: bool,
    /// Quiet time before an automatic build, in milliseconds.
    pub delay_ms: u64,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            auto: true,
            delay_ms: 250,
        }
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: "frost".to_string(),
        }
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            tab_width: 4,
            scrolloff: 4,
            suggestions: true,
            ghost_text: true,
            auto_save: true,
            auto_save_ms: 1500,
            recovery: true,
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
        self.editor.auto_save_ms = self.editor.auto_save_ms.clamp(500, 30_000);
        self.build.delay_ms = self.build.delay_ms.clamp(50, 5000);
        if !crate::ui::theme::exists(&self.theme.name) {
            tracing::warn!(theme = %self.theme.name, "unknown theme, using frost");
            self.theme.name = "frost".to_string();
        }
        self
    }

    pub fn keymap(&self) -> Keymap {
        Keymap::build(&self.keys)
    }

    /// Write the live configuration back to disk. Comments in the old file are
    /// not preserved; the settings card is the structured editor.
    pub fn save(&self) -> Result<(), String> {
        let path = paths::config_file();
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        }
        let text = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(&path, text).map_err(|error| error.to_string())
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
        assert!(config.editor.suggestions);
        assert!(config.editor.ghost_text);
        assert!(config.editor.auto_save);
        assert!(config.editor.recovery);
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
    fn a_legacy_file_source_section_is_ignored() {
        let config = toml::from_str::<Config>(
            r#"
            [tex]
            files = "texlive"
            "#,
        )
        .unwrap();
        assert_eq!(config.editor.tab_width, 4);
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
