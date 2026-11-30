// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The project check. One pass, stable rule ids, no network.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::git::{self, GitState};
use crate::tex::Severity;

use super::layout;
use super::manifest::{self, ProjectManifest};
use super::paths::{self, Target};
use super::texscan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub rule: &'static str,
    pub severity: Severity,
    /// Absolute path, or `None` for project-wide issues.
    pub path: Option<PathBuf>,
    /// One-based line.
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct CheckReport {
    pub root: PathBuf,
    pub git: GitState,
    pub issues: Vec<Issue>,
}

impl CheckReport {
    pub fn errors(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .count()
    }

    pub fn passed(&self) -> bool {
        self.errors() == 0
    }
}

/// Run every check against the project at `root`.
pub fn check(root: &Path) -> CheckReport {
    let root = if root.is_file() {
        root.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        root.to_path_buf()
    };
    let git = git::detect(&root);
    let mut checker = Checker::new(root, git.clone());
    checker.run();
    CheckReport {
        root: checker.root,
        git,
        issues: checker.issues,
    }
}

struct Checker {
    root: PathBuf,
    git: GitState,
    manifest: Option<ProjectManifest>,
    issues: Vec<Issue>,
    /// Every regular file below the root, absolute, excluding `.git`, `.github`
    /// and `build`.
    files: Vec<PathBuf>,
    /// `.tex` files that take part in the document.
    tex: Vec<PathBuf>,
    /// Files under `data/`.
    data: Vec<PathBuf>,
    /// Referenced files, relative to the root.
    referenced: HashSet<PathBuf>,
    /// Include edges, keyed by absolute path.
    edges: HashMap<PathBuf, Vec<PathBuf>>,
    /// Basenames of sources and assets, for the duplicate warning.
    basenames: HashMap<String, Vec<PathBuf>>,
}

impl Checker {
    fn new(root: PathBuf, git: GitState) -> Self {
        Self {
            root,
            git,
            manifest: None,
            issues: Vec::new(),
            files: Vec::new(),
            tex: Vec::new(),
            data: Vec::new(),
            referenced: HashSet::new(),
            edges: HashMap::new(),
            basenames: HashMap::new(),
        }
    }

    fn run(&mut self) {
        self.load_manifest();
        self.check_git_state();
        self.check_required_files();
        self.walk_project();
        self.check_entrypoints();
        self.scan_tex();
        self.check_reachability();
        self.check_cycles();
        self.check_tracked();
        self.check_ignore_file();
        self.check_build_output();
        self.finish();
    }

    fn issue(
        &mut self,
        rule: &'static str,
        path: Option<&Path>,
        line: Option<usize>,
        message: String,
    ) {
        self.issues.push(Issue {
            rule,
            severity: Severity::Error,
            path: path.map(Path::to_path_buf),
            line,
            message,
        });
    }

    fn warn(
        &mut self,
        rule: &'static str,
        path: Option<&Path>,
        line: Option<usize>,
        message: String,
    ) {
        self.issues.push(Issue {
            rule,
            severity: Severity::Warning,
            path: path.map(Path::to_path_buf),
            line,
            message,
        });
    }

    fn relative(&self, path: &Path) -> PathBuf {
        path.strip_prefix(&self.root)
            .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
    }

    fn load_manifest(&mut self) {
        match manifest::load(&self.root) {
            Ok(manifest) => {
                if manifest.shell_escape {
                    let path = self.root.join(manifest::FILE_NAME);
                    self.warn(
                        "build.shell-escape",
                        Some(&path),
                        None,
                        "shell escape is not supported by the embedded engine; minted builds will fail"
                            .to_string(),
                    );
                }
                self.manifest = Some(manifest);
            }
            Err(error) => {
                let path = self.root.join(manifest::FILE_NAME);
                let path = path.exists().then_some(path);
                self.issue(error.rule(), path.as_deref(), None, error.message());
            }
        }
    }

    fn check_git_state(&mut self) {
        match &self.git {
            GitState::Ready => {}
            GitState::Missing => self.issue(
                "root.git",
                None,
                None,
                "the `git` executable was not found; install Git to run this check".to_string(),
            ),
            GitState::NoRepository => self.issue(
                "root.repo",
                None,
                None,
                "the project root is not a Git repository; run `mut init` or `git init`"
                    .to_string(),
            ),
            GitState::ParentRepository(parent) => self.issue(
                "root.repo",
                None,
                None,
                format!(
                    "the repository root is {}, so this project is not its own repository; \
                     a paper inside a larger repository needs its own `.git`",
                    parent.display()
                ),
            ),
        }
    }

    fn check_required_files(&mut self) {
        for name in ["README.md", ".gitignore", ".editorconfig"] {
            let path = self.root.join(name);
            if !path.is_file() {
                self.issue(
                    "root.required",
                    Some(&path),
                    None,
                    format!("{name} is required at the project root"),
                );
            }
        }
    }

    fn walk_project(&mut self) {
        let root = self.root.clone();
        self.walk_dir(&root, 0);
    }

    fn walk_dir(&mut self, directory: &Path, depth: usize) {
        let Ok(read) = std::fs::read_dir(directory) else {
            return;
        };
        let mut entries: Vec<PathBuf> = read.flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for path in entries {
            let Some(name) = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if name == ".git" || name == "build" {
                continue;
            }
            let relative = self.relative(&path);
            let Ok(metadata) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.file_type().is_symlink() {
                self.issue(
                    "layout.symlink",
                    Some(&path),
                    None,
                    "symlinks are not allowed in a project; replace it with a real file or directory".to_string(),
                );
                continue;
            }
            let is_top = depth == 0;
            if metadata.is_dir() {
                if name == ".github" {
                    continue;
                }
                if is_top && !layout::allowed_root_entry(&name, &self.entrypoint_names()) {
                    self.issue(
                        "root.extra",
                        Some(&path),
                        None,
                        format!("`{name}/` is not an allowed project directory"),
                    );
                    continue;
                }
                if !layout::valid_dir_name(&name) {
                    self.issue(
                        "name.regex",
                        Some(&path),
                        None,
                        format!("directory `{name}` must be lowercase with hyphens only"),
                    );
                }
                if layout::depth_of(&relative) + 1 > layout::MAX_DEPTH {
                    self.issue(
                        "layout.depth",
                        Some(&path),
                        None,
                        format!("`{name}/` is deeper than {} directories", layout::MAX_DEPTH),
                    );
                    continue;
                }
                self.walk_dir(&path, depth + 1);
                continue;
            }
            self.files.push(path.clone());
            self.check_file(&path, &relative, &name, is_top);
        }
    }

    fn entrypoint_names(&self) -> Vec<String> {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.entrypoints.clone())
            .unwrap_or_default()
    }

    #[allow(clippy::too_many_lines)]
    fn check_file(&mut self, path: &Path, relative: &Path, name: &str, is_top: bool) {
        let first = relative
            .components()
            .next()
            .and_then(|component| component.as_os_str().to_str())
            .unwrap_or_default()
            .to_string();
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();

        if matches!(
            name.to_ascii_lowercase().as_str(),
            "makefile" | "justfile" | "latexmkrc"
        ) {
            self.issue(
                "layout.forbidden",
                Some(path),
                None,
                format!(
                    "`{name}` is not allowed; mutproject.toml and `mut` are the build interface"
                ),
            );
            return;
        }

        if is_top {
            if layout::is_exempt_file(name) {
                return;
            }
            let declared = self
                .manifest
                .as_ref()
                .is_some_and(|manifest| manifest.entrypoints.iter().any(|entry| entry == name));
            if !declared && (extension != "tex" || self.manifest.is_none()) {
                self.issue(
                    "root.extra",
                    Some(path),
                    None,
                    format!("`{name}` is not an allowed entry at the project root"),
                );
            }
            if extension == "tex" {
                self.tex.push(path.to_path_buf());
                if !declared {
                    self.basename(path, name);
                }
            }
            return;
        }

        let allowed_extensions = layout::allowed_extensions(&first);
        if allowed_extensions.is_none() && first != "scripts" {
            self.issue(
                "path.placement",
                Some(path),
                None,
                format!(
                    "`{}` is outside the allowed project directories",
                    relative.display()
                ),
            );
            return;
        }

        if !layout::valid_file_name(name) {
            self.issue(
                "name.regex",
                Some(path),
                None,
                format!("`{name}` must be lowercase with hyphens only"),
            );
        }

        if first == "scripts" {
            return;
        }
        let allowed = allowed_extensions.unwrap_or_default();

        if !allowed.contains(&extension.as_str()) {
            self.issue(
                "layout.extension",
                Some(path),
                None,
                format!(
                    "`{name}` has an extension that is not allowed under `{first}/` (allowed: {})",
                    allowed.join(" ")
                ),
            );
        }

        if first == "sections" {
            if extension == "tex" {
                if !layout::has_section_prefix(name) {
                    self.issue(
                        "name.section-prefix",
                        Some(path),
                        None,
                        format!("`{name}` needs an order prefix, for example `01-{name}`"),
                    );
                }
                self.tex.push(path.to_path_buf());
            }
            self.basename(path, name);
        } else if first == "figures" {
            if layout::generic_figure_name(name) {
                self.warn(
                    "name.figure-generic",
                    Some(path),
                    None,
                    format!("`{name}` is a generic name; name figures after their content"),
                );
            }
            self.basename(path, name);
        } else if first == "data" {
            self.data.push(path.to_path_buf());
            self.basename(path, name);
        } else if first == "bib" || first == "sty" {
            self.basename(path, name);
        }
    }

    fn basename(&mut self, path: &Path, name: &str) {
        self.basenames
            .entry(path_name(name).to_ascii_lowercase())
            .or_default()
            .push(path.to_path_buf());
    }

    fn check_entrypoints(&mut self) {
        let Some(manifest) = self.manifest.clone() else {
            // Legacy mode: no manifest, so there is nothing to compare
            // against. The root.manifest issue already explains it.
            return;
        };
        let declared: Vec<PathBuf> = manifest
            .entrypoints
            .iter()
            .map(|name| self.root.join(name))
            .collect();
        for path in &declared {
            if !path.is_file() {
                self.issue(
                    "entrypoint.list",
                    Some(path),
                    None,
                    "declared entrypoint does not exist".to_string(),
                );
                continue;
            }
            self.referenced.insert(self.relative(path));
            let text = read_text(path).unwrap_or_default();
            let commands = texscan::scan(&text);
            if !commands
                .iter()
                .any(|command| command.name == "documentclass")
            {
                self.issue(
                    "entrypoint.documentclass",
                    Some(path),
                    None,
                    "an entrypoint must contain a \\documentclass command".to_string(),
                );
            }
            for command in &commands {
                if command.name == "documentclass" {
                    if let Some(argument) = &command.argument {
                        if argument.contains('/') {
                            self.resolve_command(path, command, Target::DocumentClass);
                        }
                    }
                }
            }
        }

        // Root `.tex` files that are not declared.
        let root_tex: Vec<PathBuf> = self
            .tex
            .iter()
            .filter(|path| path.parent() == Some(self.root.as_path()))
            .cloned()
            .collect();
        for path in root_tex {
            if !declared.contains(&path) {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.issue(
                    "entrypoint.extra-tex",
                    Some(&path),
                    None,
                    format!(
                        "`{name}` is not a declared entrypoint; declare it in mutproject.toml or move it under sections/"
                    ),
                );
            }
        }

        // `\documentclass` outside entrypoints.
        for path in self.tex.clone() {
            if declared.contains(&path) {
                continue;
            }
            let Some(text) = read_text(&path) else {
                continue;
            };
            for command in texscan::scan(&text) {
                if command.name == "documentclass" {
                    self.issue(
                        "entrypoint.documentclass",
                        Some(&path),
                        Some(command.line),
                        "only declared entrypoints may contain \\documentclass; write figures inline or move this file".to_string(),
                    );
                }
            }
        }
    }

    fn scan_tex(&mut self) {
        for path in self.tex.clone() {
            let Some(text) = read_text(&path) else {
                continue;
            };
            for command in texscan::scan(&text) {
                let Some(target) = Target::from_command(&command.name) else {
                    continue;
                };
                if !command.takes_path() {
                    continue;
                }
                let Some(argument) = command.argument.clone() else {
                    continue;
                };
                if !command.braced && matches!(command.name.as_str(), "input" | "include") {
                    self.issue(
                        "path.syntax",
                        Some(&path),
                        Some(command.line),
                        format!(
                            "`\\{} {}` needs braces, write `\\{}{{{}}}`",
                            command.name, argument, command.name, argument
                        ),
                    );
                    continue;
                }
                let items: Vec<String> =
                    if matches!(command.name.as_str(), "bibliography" | "addbibresource") {
                        argument
                            .split(',')
                            .map(|item| item.trim().to_string())
                            .collect()
                    } else {
                        vec![argument.clone()]
                    };
                for item in items {
                    if item.is_empty() {
                        continue;
                    }
                    self.resolve_command(&path, &command, target);
                }
            }
        }
    }

    fn resolve_command(&mut self, file: &Path, command: &texscan::Command, target: Target) {
        let Some(argument) = command.argument.as_deref() else {
            return;
        };
        match paths::resolve(&self.root, argument, target) {
            Ok(resolved) => {
                if !paths::exists(&resolved) {
                    self.issue(
                        "path.missing",
                        Some(file),
                        Some(command.line),
                        format!("`{argument}` does not exist"),
                    );
                    return;
                }
                if !resolved.generated {
                    self.referenced.insert(resolved.relative.clone());
                }
                if matches!(target, Target::Input | Target::Include | Target::Subfile)
                    && !resolved.generated
                {
                    self.edges
                        .entry(file.to_path_buf())
                        .or_default()
                        .push(resolved.absolute);
                }
            }
            Err(error) => {
                let message = format!("`{argument}`: {}", error.message());
                self.issue(error.rule(), Some(file), Some(command.line), message);
            }
        }
    }

    fn check_reachability(&mut self) {
        let Some(manifest) = self.manifest.clone() else {
            return;
        };
        let mut visited: HashSet<PathBuf> = HashSet::new();
        let mut queue: Vec<PathBuf> = manifest
            .entrypoints
            .iter()
            .map(|name| self.root.join(name))
            .collect();
        while let Some(path) = queue.pop() {
            if !visited.insert(path.clone()) {
                continue;
            }
            if let Some(next) = self.edges.get(&path) {
                queue.extend(next.iter().cloned());
            }
        }
        for path in self.tex.clone() {
            let first = path
                .strip_prefix(&self.root)
                .ok()
                .and_then(|relative| relative.components().next())
                .and_then(|component| component.as_os_str().to_str())
                .unwrap_or_default()
                .to_string();
            if first != "sections" {
                continue;
            }
            if !visited.contains(&path) {
                self.issue(
                    "include.orphan",
                    Some(&path),
                    None,
                    "this file is not reachable from any entrypoint".to_string(),
                );
            }
        }
    }

    fn check_cycles(&mut self) {
        let Some(manifest) = self.manifest.clone() else {
            return;
        };
        let mut colors: HashMap<PathBuf, u8> = HashMap::new();
        let mut stack: Vec<PathBuf> = Vec::new();
        let mut reported: HashSet<String> = HashSet::new();
        for name in &manifest.entrypoints {
            let root = self.root.join(name);
            self.visit_cycle(&root, &mut colors, &mut stack, &mut reported);
        }
    }

    fn visit_cycle(
        &mut self,
        node: &Path,
        colors: &mut HashMap<PathBuf, u8>,
        stack: &mut Vec<PathBuf>,
        reported: &mut HashSet<String>,
    ) {
        match colors.get(node) {
            Some(1) => {
                if let Some(position) = stack.iter().position(|entry| entry == node) {
                    let mut chain: Vec<String> = stack[position..]
                        .iter()
                        .map(|entry| self.relative(entry).display().to_string())
                        .collect();
                    chain.push(self.relative(node).display().to_string());
                    let message = format!("include cycle: {}", chain.join(" -> "));
                    if reported.insert(message.clone()) {
                        let path = node.to_path_buf();
                        self.issue("include.cycle", Some(&path), None, message);
                    }
                }
                return;
            }
            Some(2) => return,
            _ => {}
        }
        colors.insert(node.to_path_buf(), 1);
        stack.push(node.to_path_buf());
        let next = self.edges.get(node).cloned().unwrap_or_default();
        for edge in next {
            self.visit_cycle(&edge, colors, stack, reported);
        }
        stack.pop();
        colors.insert(node.to_path_buf(), 2);
    }

    fn check_tracked(&mut self) {
        if !self.git.is_ready() {
            return;
        }
        let Ok(tracked) = git::tracked(&self.root) else {
            return;
        };
        let mut references: Vec<PathBuf> = self.referenced.iter().cloned().collect();
        references.sort();
        for relative in references {
            if !tracked.contains(&relative) {
                let path = self.root.join(&relative);
                self.issue(
                    "git.tracked",
                    Some(&path),
                    None,
                    format!(
                        "`{}` is referenced but not tracked by Git",
                        relative.display()
                    ),
                );
            }
        }
        for path in self.data.clone() {
            let relative = self.relative(&path);
            if !tracked.contains(&relative) {
                self.issue(
                    "git.tracked",
                    Some(&path),
                    None,
                    format!("`{}` is not tracked by Git", relative.display()),
                );
            }
        }
        let mut generated: Vec<&PathBuf> = tracked
            .iter()
            .filter(|path| layout::is_generated_path(path))
            .collect();
        generated.sort();
        for relative in generated {
            let path = self.root.join(relative);
            self.issue(
                "generated.tracked",
                Some(&path),
                None,
                format!(
                    "`{}` is generated and must not be tracked",
                    relative.display()
                ),
            );
        }
    }

    fn check_ignore_file(&mut self) {
        if !self.git.is_ready() || !self.root.join(".gitignore").is_file() {
            return;
        }
        let samples = [
            "build/main.pdf",
            "main.aux",
            "main.log",
            "main.out",
            "main.toc",
            "main.bbl",
            "main.synctex.gz",
        ];
        let missing: Vec<&str> = samples
            .iter()
            .copied()
            .filter(|sample| !git::is_ignored(&self.root, sample))
            .collect();
        if !missing.is_empty() {
            let path = self.root.join(".gitignore");
            self.issue(
                "generated.ignore",
                Some(&path),
                None,
                format!(".gitignore does not ignore: {}", missing.join(", ")),
            );
        }
    }

    fn check_build_output(&mut self) {
        let Ok(read) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|extension| extension == "pdf") {
                self.warn(
                    "build.output",
                    Some(&path),
                    None,
                    "compiled PDFs belong in build/".to_string(),
                );
            }
        }
    }

    fn finish(&mut self) {
        let mut duplicates: Vec<(String, Vec<PathBuf>)> = self
            .basenames
            .iter()
            .filter(|(_, paths)| paths.len() > 1)
            .map(|(name, paths)| (name.clone(), paths.clone()))
            .collect();
        duplicates.sort();
        for (name, paths) in duplicates {
            for path in &paths {
                let others: Vec<String> = paths
                    .iter()
                    .filter(|other| *other != path)
                    .map(|other| self.relative(other).display().to_string())
                    .collect();
                self.warn(
                    "name.duplicate",
                    Some(path),
                    None,
                    format!("`{name}` is also used by {}", others.join(", ")),
                );
            }
        }
        self.issues.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then(left.line.cmp(&right.line))
                .then(left.rule.cmp(right.rule))
                .then(left.message.cmp(&right.message))
        });
        self.issues.dedup();
    }
}

fn path_name(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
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
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mut-check-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn valid_project(name: &str) -> PathBuf {
        let root = scratch(name);
        write(
            &root,
            "mutproject.toml",
            "schema = 1\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"main.tex\"\n",
        );
        write(&root, "README.md", "# paper\n");
        write(&root, ".editorconfig", "root = true\n");
        write(
            &root,
            ".gitignore",
            "build/\n*.aux\n*.log\n*.out\n*.toc\n*.bbl\n*.synctex.gz\n",
        );
        write(
            &root,
            "main.tex",
            "\\documentclass{article}\n\\begin{document}\n\\input{sections/01-introduction}\n\\end{document}\n",
        );
        write(&root, "sections/01-introduction.tex", "Hello.\n");
        root
    }

    fn rules(report: &CheckReport) -> Vec<&'static str> {
        report.issues.iter().map(|issue| issue.rule).collect()
    }

    #[test]
    fn a_valid_project_has_only_the_git_error_without_a_repository() {
        let root = valid_project("valid");
        let report = check(&root);
        assert!(
            report
                .issues
                .iter()
                .all(|issue| issue.rule == "root.repo" || issue.rule == "root.git"),
            "unexpected issues: {:?}",
            report.issues
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_manifest_is_an_error() {
        let root = scratch("no-manifest");
        let report = check(&root);
        assert!(rules(&report).contains(&"root.manifest"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_extra_root_entries() {
        let root = valid_project("extra");
        write(&root, "notes.txt", "hi\n");
        let report = check(&root);
        assert!(rules(&report).contains(&"root.extra"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_undeclared_root_tex() {
        let root = valid_project("extra-tex");
        write(&root, "other.tex", "\\documentclass{article}\n");
        let report = check(&root);
        assert!(rules(&report).contains(&"entrypoint.extra-tex"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn orphans_are_errors() {
        let root = valid_project("orphan");
        write(&root, "sections/02-orphan.tex", "Nobody includes me.\n");
        let report = check(&root);
        assert!(rules(&report).contains(&"include.orphan"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cycles_are_errors() {
        let root = valid_project("cycle");
        write(
            &root,
            "sections/01-introduction.tex",
            "\\input{sections/02-method}\n",
        );
        write(
            &root,
            "sections/02-method.tex",
            "\\input{sections/01-introduction}\n",
        );
        let report = check(&root);
        assert!(rules(&report).contains(&"include.cycle"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn paths_must_be_root_relative_and_exist() {
        let root = valid_project("paths");
        write(
            &root,
            "main.tex",
            "\\documentclass{article}\n\\begin{document}\n\\input{../escape}\n\\includegraphics{figures/missing}\n\\end{document}\n",
        );
        let report = check(&root);
        let rules = rules(&report);
        assert!(rules.contains(&"path.parent"));
        assert!(rules.contains(&"path.missing"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn placement_is_enforced() {
        let root = valid_project("placement");
        write(&root, "sections/plot.png", "not an image\n");
        let report = check(&root);
        assert!(rules(&report).contains(&"layout.extension"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn section_prefix_is_checked() {
        let root = valid_project("prefix");
        write(
            &root,
            "sections/background.tex",
            "\\input{sections/01-introduction}\n",
        );
        write(
            &root,
            "main.tex",
            "\\documentclass{article}\n\\begin{document}\n\\input{sections/background}\n\\end{document}\n",
        );
        let report = check(&root);
        assert!(rules(&report).contains(&"name.section-prefix"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn symlinks_are_rejected() {
        let root = valid_project("symlink");
        let target = root.join("sections/01-introduction.tex");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, root.join("sections/02-link.tex")).unwrap();
            let report = check(&root);
            assert!(rules(&report).contains(&"layout.symlink"));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn braces_are_required_for_inputs() {
        let root = valid_project("syntax");
        write(
            &root,
            "main.tex",
            "\\documentclass{article}\n\\begin{document}\n\\input sections/01-introduction\n\\end{document}\n",
        );
        let report = check(&root);
        assert!(rules(&report).contains(&"path.syntax"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scripts_are_allowed_with_free_extensions() {
        let root = valid_project("scripts");
        write(&root, "scripts/build-plot.sh", "#!/bin/sh\n");
        let report = check(&root);
        let rules = rules(&report);
        assert!(!rules.contains(&"path.placement"), "{rules:?}");
        assert!(!rules.contains(&"layout.extension"), "{rules:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reported_issues_carry_a_path() {
        let root = valid_project("path-issues");
        write(&root, "sections/02-orphan.tex", "text\n");
        let report = check(&root);
        let issue = report
            .issues
            .iter()
            .find(|issue| issue.rule == "include.orphan")
            .unwrap();
        assert!(issue.path.is_some());
        let _ = fs::remove_dir_all(&root);
    }
}
