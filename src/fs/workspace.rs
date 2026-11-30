// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Workspace roots, the dependency graph and the file tree.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

const SKIP_DIRS: [&str; 6] = [".git", "target", "node_modules", "build", "out", ".cache"];
const MAX_DEPENDENCY_DEPTH: usize = 32;

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub is_dir: bool,
    pub is_root_file: bool,
}

#[derive(Debug, Default)]
pub struct Workspace {
    root: PathBuf,
    root_file: Option<PathBuf>,
    deps: Vec<PathBuf>,
    entries: Vec<Entry>,
    expanded: HashSet<PathBuf>,
    pub filter: String,
    pub selected: usize,
}

impl Workspace {
    /// Find the root that belongs to `target`. A `.tex` file is preferred;
    /// otherwise the first document in the directory is used.
    pub fn discover(target: &Path) -> Self {
        let target = if target.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            target.to_path_buf()
        };
        let start = if target.is_dir() {
            target.clone()
        } else {
            target
                .parent()
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
        };
        let root_file = find_root(&start, &target);
        let root = root_file
            .as_deref()
            .and_then(Path::parent)
            .map_or_else(|| start.clone(), Path::to_path_buf);

        let mut workspace = Self {
            root,
            root_file,
            ..Self::default()
        };
        if let Some(file) = workspace.root_file.clone() {
            workspace.expanded.insert(workspace.root.clone());
            workspace.expand_to(&file);
        }
        workspace.refresh();
        workspace
    }

    pub fn from_root_file(file: &Path) -> Self {
        Self::discover(file)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn root_file(&self) -> Option<&Path> {
        self.root_file.as_deref()
    }

    pub fn deps(&self) -> &[PathBuf] {
        &self.deps
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        self.entries.get(self.selected)
    }

    pub fn expanded(&self) -> impl Iterator<Item = &PathBuf> {
        self.expanded.iter()
    }

    pub fn restore_expanded(&mut self, directories: impl IntoIterator<Item = PathBuf>) {
        for directory in directories {
            if directory.starts_with(&self.root) {
                self.expanded.insert(directory);
            }
        }
        self.rebuild();
    }

    pub fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    /// Recompute the dependency graph and rebuild the visible tree.
    pub fn refresh(&mut self) {
        let Some(root_file) = self.root_file.clone() else {
            self.deps.clear();
            self.entries.clear();
            return;
        };
        self.root = root_file
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        self.deps = dependencies(&root_file);
        self.expand_to(&root_file);
        self.rebuild();
    }

    /// Make `file` the active root and refresh the graph.
    pub fn set_root(&mut self, file: &Path) {
        self.root_file = Some(file.to_path_buf());
        self.root = file
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        self.expanded.insert(self.root.clone());
        self.expand_to(file);
        self.refresh();
        self.selected = 0;
    }

    pub fn set_filter(&mut self, filter: String) {
        self.filter = filter;
        self.selected = 0;
        self.rebuild();
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_path_buf());
        }
        self.rebuild();
    }

    pub fn select(&mut self, up: bool) {
        if self.entries.is_empty() {
            self.selected = 0;
            return;
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        } else {
            self.selected = (self.selected + 1).min(self.entries.len() - 1);
        }
    }

    pub fn expand_to(&mut self, path: &Path) {
        let mut current = path.parent();
        while let Some(directory) = current {
            if !directory.starts_with(&self.root) {
                break;
            }
            self.expanded.insert(directory.to_path_buf());
            if directory == self.root {
                break;
            }
            current = directory.parent();
        }
    }

    fn rebuild(&mut self) {
        self.entries.clear();
        if self.filter.trim().is_empty() {
            self.walk(&self.root.clone(), 0);
        } else {
            self.walk_filtered(&self.root.clone(), &self.root.clone());
        }
        if self.entries.is_empty() {
            self.selected = 0;
        } else {
            self.selected = self.selected.min(self.entries.len() - 1);
        }
    }

    fn walk(&mut self, directory: &Path, depth: usize) {
        let Ok(read) = std::fs::read_dir(directory) else {
            return;
        };
        let mut children: Vec<PathBuf> = read
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| !skipped(path))
            .collect();
        children.sort_by(|left, right| {
            let left_dir = left.is_dir();
            let right_dir = right.is_dir();
            right_dir
                .cmp(&left_dir)
                .then_with(|| file_name(left).cmp(&file_name(right)))
        });
        for path in children {
            let is_dir = path.is_dir();
            self.entries.push(Entry {
                is_root_file: self.root_file.as_deref() == Some(path.as_path()),
                path: path.clone(),
                depth,
                is_dir,
            });
            if is_dir && self.expanded.contains(&path) {
                self.walk(&path, depth + 1);
            }
        }
    }

    fn walk_filtered(&mut self, directory: &Path, root: &Path) {
        let Ok(read) = std::fs::read_dir(directory) else {
            return;
        };
        let mut children: Vec<PathBuf> = read
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| !skipped(path))
            .collect();
        children.sort();
        let needle = self.filter.to_lowercase();
        for path in children {
            if path.is_dir() {
                self.walk_filtered(&path, root);
                continue;
            }
            let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
            if relative.to_lowercase().contains(&needle) {
                self.entries.push(Entry {
                    is_root_file: self.root_file.as_deref() == Some(path.as_path()),
                    path,
                    depth: 0,
                    is_dir: false,
                });
            }
        }
    }
}

fn skipped(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

fn find_root(start: &Path, target: &Path) -> Option<PathBuf> {
    if target.is_file()
        && target.extension().is_some_and(|ext| ext == "tex")
        && read_text(target).is_some_and(|text| has_documentclass(&text))
    {
        return Some(target.to_path_buf());
    }

    // A root may sit in an ancestor directory when the target is an included
    // section.
    let mut directory = Some(start.to_path_buf());
    for _ in 0..4 {
        let Some(current) = directory else {
            break;
        };
        let mut best: Option<(usize, PathBuf)> = None;
        for file in tex_files(&current) {
            let Some(text) = read_text(&file) else {
                continue;
            };
            if !has_documentclass(&text) {
                continue;
            }
            let score = if target.is_file() && includes_file(&file, &text, target) {
                4
            } else if file == target {
                5
            } else {
                1
            };
            if best.as_ref().is_none_or(|(current, _)| score > *current) {
                best = Some((score, file));
            }
        }
        if let Some((_, file)) = best {
            return Some(file);
        }
        directory = current.parent().map(Path::to_path_buf);
    }

    if target.is_file() && target.extension().is_some_and(|ext| ext == "tex") {
        return Some(target.to_path_buf());
    }
    tex_files(start).into_iter().next()
}

fn tex_files(directory: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file() && path.extension().is_some_and(|ext| ext == "tex") && !skipped(path)
        })
        .collect();
    files.sort();
    files
}

fn has_documentclass(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start();
        !line.starts_with('%') && line.starts_with("\\documentclass")
    })
}

fn includes_file(root: &Path, text: &str, target: &Path) -> bool {
    let base = root.parent().unwrap_or_else(|| Path::new("."));
    for name in inputs(text) {
        if let Some(path) = resolve_input(base, &name) {
            if path == target {
                return true;
            }
        }
    }
    false
}

/// Every input reachable from `root`, root first.
pub fn dependencies(root: &Path) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut ordered = Vec::new();
    visit(root, 0, &mut seen, &mut ordered);
    ordered
}

fn visit(file: &Path, depth: usize, seen: &mut HashSet<PathBuf>, ordered: &mut Vec<PathBuf>) {
    if depth > MAX_DEPENDENCY_DEPTH {
        return;
    }
    let canonical = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    if !seen.insert(canonical) {
        return;
    }
    ordered.push(file.to_path_buf());
    let Some(text) = read_text(file) else {
        return;
    };
    let base = file.parent().unwrap_or_else(|| Path::new("."));
    for name in inputs(&text) {
        if let Some(path) = resolve_input(base, &name) {
            visit(&path, depth + 1, seen, ordered);
        }
    }
    for name in bibliographies(&text) {
        if let Some(path) = resolve_bib(base, &name) {
            let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
            if seen.insert(canonical) {
                ordered.push(path);
            }
        }
    }
}

pub fn inputs(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with('%') {
            continue;
        }
        for command in ["\\input{", "\\include{", "\\subfile{"] {
            let mut rest = line;
            while let Some(position) = rest.find(command) {
                let after = &rest[position + command.len()..];
                if let Some(end) = after.find('}') {
                    let name = after[..end].trim();
                    if !name.is_empty() {
                        names.push(name.to_string());
                    }
                    rest = &after[end + 1..];
                } else {
                    break;
                }
            }
        }
    }
    names
}

fn bibliographies(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with('%') {
            continue;
        }
        if let Some(position) = line.find("\\bibliography{") {
            let after = &line[position + "\\bibliography{".len()..];
            if let Some(end) = after.find('}') {
                for name in after[..end].split(',') {
                    let name = name.trim();
                    if !name.is_empty() {
                        names.push(name.to_string());
                    }
                }
            }
        }
    }
    names
}

fn resolve_input(base: &Path, name: &str) -> Option<PathBuf> {
    let candidate = base.join(name);
    if candidate.is_file() {
        return Some(candidate);
    }
    if candidate.extension().is_none() {
        let with_extension = candidate.with_extension("tex");
        if with_extension.is_file() {
            return Some(with_extension);
        }
    }
    None
}

fn resolve_bib(base: &Path, name: &str) -> Option<PathBuf> {
    let candidate = base.join(name);
    if candidate.is_file() {
        return Some(candidate);
    }
    let with_extension = candidate.with_extension("bib");
    with_extension.is_file().then_some(with_extension)
}

fn read_text(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > 4 * 1024 * 1024 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex")
    }

    #[test]
    fn finds_the_root_from_an_included_section() {
        let intro = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/paper/sections/01-introduction.tex");
        let workspace = Workspace::discover(&intro);
        assert_eq!(
            workspace.root_file().unwrap().canonicalize().unwrap(),
            paper().canonicalize().unwrap()
        );
    }

    #[test]
    fn builds_the_dependency_graph() {
        let workspace = Workspace::discover(&paper());
        let names: Vec<String> = workspace
            .deps()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"paper.tex".to_string()));
        assert!(names.contains(&"01-introduction.tex".to_string()));
        assert!(names.contains(&"02-method.tex".to_string()));
    }

    #[test]
    fn filters_the_tree_by_path() {
        let mut workspace = Workspace::discover(&paper());
        workspace.set_filter("method".to_string());
        assert!(!workspace.entries().is_empty());
        assert!(workspace
            .entries()
            .iter()
            .all(|entry| entry.path.to_string_lossy().contains("method")));
    }
}
