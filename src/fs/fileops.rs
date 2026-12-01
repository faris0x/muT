// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! File dialog state and path helpers.
//!
//! The dialog keeps a directory and a name. Directories are entered by
//! selection, so the name stays a single file name and cannot escape the
//! current directory through a typed path.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMode {
    Open,
    SaveAs,
    NewFile,
    NewFolder,
    Rename,
}

impl FileMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Open => " Open ",
            Self::SaveAs => " Save as ",
            Self::NewFile => " New file ",
            Self::NewFolder => " New folder ",
            Self::Rename => " Rename ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct FileDialogState {
    pub mode: FileMode,
    pub directory: PathBuf,
    pub input: String,
    pub entries: Vec<FileEntry>,
    pub selected: usize,
    /// The original path for Rename.
    pub source: Option<PathBuf>,
    /// A directory above which the dialog may not navigate.
    pub boundary: Option<PathBuf>,
    /// A prefilled name is replaced by the first typed character.
    pub replace_on_type: bool,
}

impl FileDialogState {
    pub fn new(mode: FileMode, directory: PathBuf, input: String) -> Self {
        let directory = directory
            .canonicalize()
            .or_else(|_| std::path::absolute(&directory))
            .unwrap_or(directory);
        let replace_on_type = mode == FileMode::SaveAs && !input.is_empty();
        let mut state = Self {
            mode,
            directory,
            input,
            entries: Vec::new(),
            selected: 0,
            source: None,
            boundary: None,
            replace_on_type,
        };
        state.refresh();
        state
    }

    pub fn for_rename(path: &Path) -> Self {
        let directory = path
            .parent()
            .map_or_else(|| PathBuf::from("."), std::path::Path::to_path_buf);
        let input = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut state = Self::new(FileMode::Rename, directory, input);
        state.source = Some(path.to_path_buf());
        state
    }

    pub fn refresh(&mut self) {
        self.entries.clear();
        if let Some(parent) = self.directory.parent() {
            let allowed = self
                .boundary
                .as_ref()
                .is_none_or(|boundary| parent.starts_with(boundary));
            if allowed {
                self.entries.push(FileEntry {
                    name: "..".to_string(),
                    path: parent.to_path_buf(),
                    is_dir: true,
                });
            }
        }
        let Ok(read) = std::fs::read_dir(&self.directory) else {
            return;
        };
        let mut entries: Vec<FileEntry> = read
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                let path = entry.path();
                let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
                Some(FileEntry { name, path, is_dir })
            })
            .collect();
        entries.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        self.entries.extend(entries);
        self.selected = self
            .entries
            .iter()
            .position(|entry| entry.name == self.input)
            .unwrap_or(0);
    }

    pub fn selected(&self) -> Option<&FileEntry> {
        self.entries.get(self.selected)
    }

    pub fn move_selection(&mut self, up: bool) {
        if self.entries.is_empty() {
            return;
        }
        self.selected = if up {
            self.selected.saturating_sub(1)
        } else {
            (self.selected + 1).min(self.entries.len() - 1)
        };
    }

    pub fn page(&mut self, up: bool, amount: usize) {
        if self.entries.is_empty() {
            return;
        }
        self.selected = if up {
            self.selected.saturating_sub(amount)
        } else {
            (self.selected + amount).min(self.entries.len() - 1)
        };
    }

    pub fn enter_selected(&mut self) -> bool {
        let Some(entry) = self.selected().cloned() else {
            return false;
        };
        if !entry.is_dir {
            self.input = entry.name;
            self.replace_on_type = false;
            return false;
        }
        if self
            .boundary
            .as_ref()
            .is_some_and(|boundary| !entry.path.starts_with(boundary))
        {
            return false;
        }
        self.directory = entry.path.clone();
        self.input.clear();
        self.refresh();
        true
    }

    pub fn parent(&mut self) {
        let Some(parent) = self.directory.parent() else {
            return;
        };
        if self
            .boundary
            .as_ref()
            .is_some_and(|boundary| !parent.starts_with(boundary))
        {
            return;
        }
        self.directory = parent.to_path_buf();
        self.input.clear();
        self.refresh();
    }

    pub fn complete(&mut self) -> bool {
        let Some(entry) = self.selected().cloned() else {
            return false;
        };
        if entry.is_dir {
            return self.enter_selected();
        }
        self.input = entry.name;
        self.replace_on_type = false;
        false
    }

    /// The path the dialog would act on.
    pub fn target(&self) -> Option<PathBuf> {
        let input = self.input.trim();
        if !input.is_empty() {
            let path = Path::new(input);
            return Some(if path.is_absolute() {
                path.to_path_buf()
            } else {
                self.directory.join(path)
            });
        }
        let entry = self.selected()?;
        (!entry.is_dir).then(|| entry.path.clone())
    }

    /// Check that the name is a single path component.
    pub fn input_is_simple(&self) -> bool {
        let input = self.input.trim();
        !input.is_empty()
            && !input.contains('/')
            && !input.contains('\\')
            && input != "."
            && input != ".."
    }
}

/// `name copy.ext`, then `name copy 2.ext`, and so on.
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned());
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned());
    let base = stem.unwrap_or_else(|| "copy".to_string());
    for index in 1..10_000 {
        let name = if index == 1 {
            format!("{base} copy")
        } else {
            format!("{base} copy {index}")
        };
        let candidate = match &extension {
            Some(extension) => parent.join(format!("{name}.{extension}")),
            None => parent.join(name),
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

pub fn directory_for(current: Option<&Path>, workspace: &Path) -> PathBuf {
    current
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(|| (!workspace.as_os_str().is_empty()).then(|| workspace.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_name(current: Option<&Path>) -> String {
    current.and_then(Path::file_name).map_or_else(
        || "untitled.tex".to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mut-dialog-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("chapters")).unwrap();
        std::fs::write(dir.join("paper.tex"), "x").unwrap();
        std::fs::write(dir.join(".hidden"), "x").unwrap();
        dir
    }

    #[test]
    fn lists_directories_first_and_hides_dotfiles() {
        let dir = temp("list");
        let state = FileDialogState::new(FileMode::SaveAs, dir.clone(), String::new());
        let names: Vec<&str> = state
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["..", "chapters", "paper.tex"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn enters_and_leaves_directories() {
        let dir = temp("enter");
        let mut state = FileDialogState::new(FileMode::Open, dir.clone(), String::new());
        state.selected = 1;
        assert!(state.enter_selected());
        assert!(state.directory.ends_with("chapters"));
        state.parent();
        assert_eq!(state.directory, dir.canonicalize().unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn target_prefers_typed_input() {
        let dir = temp("target");
        let mut state = FileDialogState::new(FileMode::SaveAs, dir.clone(), String::new());
        state.input = "notes.tex".to_string();
        assert_eq!(state.target(), Some(dir.join("notes.tex")));
        state.input.clear();
        state.selected = 2;
        assert_eq!(state.target(), Some(dir.join("paper.tex")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_boundary_stops_parent_navigation() {
        let dir = temp("boundary");
        let nested = dir.join("chapters");
        let mut state = FileDialogState::new(FileMode::NewFile, nested.clone(), String::new());
        state.boundary = Some(dir.clone());
        state.parent();
        assert_eq!(state.directory, dir.canonicalize().unwrap());
        state.parent();
        assert_eq!(state.directory, dir.canonicalize().unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn input_rejects_path_separators() {
        let dir = temp("simple");
        let mut state = FileDialogState::new(FileMode::SaveAs, dir.clone(), "a/b".to_string());
        assert!(!state.input_is_simple());
        state.input = "ok.tex".to_string();
        assert!(state.input_is_simple());
        let _ = std::fs::remove_dir_all(dir);
    }
}
