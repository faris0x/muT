// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! One session file per project: which files were open, where the cursors
//! were, and which tree directories were expanded.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedCursor {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Session {
    /// The project root this session belongs to, for reference.
    #[serde(default)]
    pub project: Option<PathBuf>,
    pub root_file: Option<PathBuf>,
    pub active: Option<PathBuf>,
    pub open: Vec<PathBuf>,
    pub cursors: Vec<SavedCursor>,
    pub expanded: Vec<PathBuf>,
}

impl Session {
    pub fn cursor_for(&self, path: &Path) -> Option<(usize, usize)> {
        self.cursors
            .iter()
            .find(|cursor| cursor.path == path)
            .map(|cursor| (cursor.line, cursor.col))
    }
}

fn directory() -> PathBuf {
    crate::config::paths::state_dir().join("sessions")
}

/// A stable file name for a project root.
fn key(project: &Path) -> String {
    let path = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn file(project: &Path) -> PathBuf {
    directory().join(format!("{}.toml", key(project)))
}

pub fn load(project: &Path) -> Option<Session> {
    let text = std::fs::read_to_string(file(project)).ok()?;
    toml::from_str(&text).ok()
}

pub fn save(project: &Path, session: &Session) -> Result<(), String> {
    let path = file(project);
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
            project: Some(PathBuf::from("/tmp/paper")),
            root_file: Some(PathBuf::from("/tmp/paper/paper.tex")),
            active: Some(PathBuf::from("/tmp/paper/paper.tex")),
            open: vec![PathBuf::from("/tmp/paper/intro.tex")],
            cursors: vec![SavedCursor {
                path: PathBuf::from("/tmp/paper/paper.tex"),
                line: 12,
                col: 3,
            }],
            expanded: Vec::new(),
        };
        let text = toml::to_string(&session).unwrap();
        let parsed: Session = toml::from_str(&text).unwrap();
        assert_eq!(parsed.active, session.active);
        assert_eq!(
            parsed.cursor_for(Path::new("/tmp/paper/paper.tex")),
            Some((12, 3))
        );
    }

    #[test]
    fn different_projects_get_different_files() {
        assert_ne!(file(Path::new("/tmp/one")), file(Path::new("/tmp/two")));
    }
}
