// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The small session file: which files were open, where the cursors were,
//! and which tree directories were expanded.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedCursor {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Session {
    pub root_file: Option<PathBuf>,
    pub active: Option<PathBuf>,
    pub open: Vec<PathBuf>,
    pub cursors: Vec<SavedCursor>,
    pub expanded: Vec<PathBuf>,
}

impl Session {
    pub fn cursor_for(&self, path: &std::path::Path) -> Option<(usize, usize)> {
        self.cursors
            .iter()
            .find(|cursor| cursor.path == path)
            .map(|cursor| (cursor.line, cursor.col))
    }
}

fn file() -> PathBuf {
    crate::config::paths::state_dir().join("session.toml")
}

pub fn load() -> Option<Session> {
    let text = std::fs::read_to_string(file()).ok()?;
    toml::from_str(&text).ok()
}

pub fn save(session: &Session) -> Result<(), String> {
    let path = file();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let text = toml::to_string_pretty(session).map_err(|error| error.to_string())?;
    std::fs::write(&path, text).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let session = Session {
            root_file: Some(PathBuf::from("/tmp/paper.tex")),
            active: Some(PathBuf::from("/tmp/paper.tex")),
            open: vec![PathBuf::from("/tmp/intro.tex")],
            cursors: vec![SavedCursor {
                path: PathBuf::from("/tmp/paper.tex"),
                line: 12,
                col: 3,
            }],
            expanded: Vec::new(),
        };
        let text = toml::to_string(&session).unwrap();
        let parsed: Session = toml::from_str(&text).unwrap();
        assert_eq!(parsed.active, session.active);
        assert_eq!(
            parsed.cursor_for(std::path::Path::new("/tmp/paper.tex")),
            Some((12, 3))
        );
    }
}
