// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The completion index: everything a document can name.
//!
//! The embedded knowledge base covers the kernel, the standard classes and a
//! broad set of packages. A project adds its own definitions, labels,
//! citations and files, and every package the document loads is scanned so
//! its commands complete too. The index is built off the UI thread and
//! replaced when the document's package list changes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::tex::knowledge::{self, Definition, Kind};

const MAX_PROJECT_FILES: usize = 600;
const MAX_PROJECT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_PACKAGE_DEPTH: usize = 4;
const SKIP_DIRS: [&str; 7] = [
    ".git",
    "build",
    "target",
    "node_modules",
    "out",
    ".cache",
    ".venv",
];
static FILE_CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
static DEFINITION_CACHE: Mutex<Option<HashMap<String, Vec<Definition>>>> = Mutex::new(None);

const IMAGE_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "pdf", "eps", "svg", "webp", "gif", "tiff",
];

/// Where a package or class file is read from.
pub trait Resolve: Sync {
    fn read(&self, name: &str) -> Option<String>;
}

/// The machine's TeX Live through kpathsea, then Shelf's packs.
#[derive(Debug, Default)]
pub struct SystemResolver {
    roots: Vec<PathBuf>,
}

impl SystemResolver {
    pub fn new(root: Option<&Path>) -> Self {
        let mut roots = Vec::new();
        if let Some(root) = root {
            roots.push(root.to_path_buf());
            roots.push(root.join("tex"));
            roots.push(root.join("packages"));
        }
        Self { roots }
    }

    fn local(&self, name: &str) -> Option<String> {
        for root in &self.roots {
            let path = root.join(name);
            if path.is_file() {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    return Some(text);
                }
            }
        }
        None
    }
}

impl Resolve for SystemResolver {
    fn read(&self, name: &str) -> Option<String> {
        {
            let cache = FILE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(map) = cache.as_ref() {
                if let Some(text) = map.get(name) {
                    return text.clone();
                }
            }
        }
        if let Some(text) = self.local(name) {
            cache_file(name, Some(text.clone()));
            return Some(text);
        }
        if which("kpsewhich") {
            if let Ok(output) = std::process::Command::new("kpsewhich").arg(name).output() {
                if output.status.success() {
                    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !path.is_empty() {
                        if let Ok(text) = std::fs::read_to_string(&path) {
                            cache_file(name, Some(text.clone()));
                            return Some(text);
                        }
                    }
                }
            }
        }
        let text = crate::tex::shelf_source::read_file(name);
        cache_file(name, text.clone());
        text
    }
}

fn cache_file(name: &str, text: Option<String>) {
    let mut cache = FILE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache
        .get_or_insert_with(HashMap::new)
        .insert(name.to_string(), text);
}

fn which(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

#[derive(Debug, Default)]
pub struct CompletionIndex {
    pub commands: Vec<Definition>,
    pub environments: Vec<Definition>,
    pub labels: Vec<String>,
    pub citations: Vec<String>,
    /// Project files for `\input` and friends, relative and without `.tex`.
    pub files: Vec<String>,
    /// Image files for `\includegraphics`, relative and without extension.
    pub graphics: Vec<String>,
    pub packages: Vec<String>,
    pub bib_styles: Vec<String>,
    /// Command uses in the project, for ranking the popup.
    pub usage: HashMap<String, u32>,
    /// Packages and classes the project loads.
    pub loaded: HashSet<String>,
}

impl CompletionIndex {
    /// The embedded index alone. Used before a project scan finishes and
    /// when no project is open.
    pub fn baseline() -> Self {
        let mut index = Self {
            packages: knowledge::package_names()
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
            bib_styles: knowledge::bib_styles()
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
            loaded: HashSet::from(["latex".to_string(), "fontmath".to_string()]),
            ..Self::default()
        };
        index.add_definitions(knowledge::definitions().to_vec());
        index
    }

    /// Build from project sources, plus the class and packages they load.
    /// `project_files` are the paths the project scan found, used for file
    /// and image completion even when the file is not a text source.
    pub fn from_sources(
        sources: &[(String, String)],
        project_files: &[String],
        resolver: &dyn Resolve,
    ) -> Self {
        let mut index = Self::baseline();
        let mut project_definitions = Vec::new();
        let mut packages = Vec::new();
        let mut labels = Vec::new();
        let mut citations = Vec::new();
        let mut files = Vec::new();
        let mut graphics = Vec::new();
        let mut bib_paths = Vec::new();
        let mut usage: HashMap<String, u32> = HashMap::new();

        for (name, text) in sources {
            project_definitions.extend(knowledge::scan_definitions(text, "project"));
            collect_loaded(text, &mut packages);
            collect_labels(text, &mut labels);
            collect_bibitems(text, &mut citations);
            count_commands(text, &mut usage);
            if name.to_ascii_lowercase().ends_with(".bib") {
                bib_paths.push(name.clone());
                citations.extend(read_bib_keys(text));
            }
        }

        for name in project_files {
            let path = Path::new(name);
            let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
                continue;
            };
            let ext = ext.to_ascii_lowercase();
            if ext == "tex" {
                files.push(stem_of(name));
            } else if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
                graphics.push(stem_of(name));
            }
        }

        let mut definitions = project_definitions;
        index.labels = sorted_unique(labels);
        index.citations.extend(citations);
        index.files = sorted_unique(files);
        index.graphics = sorted_unique(graphics);
        index.citations = sorted_unique(index.citations);
        index.usage = usage;
        index.loaded.extend(packages.iter().cloned());

        let mut visited = HashSet::new();
        let mut queue: Vec<(String, usize)> = Vec::new();
        for name in &packages {
            let sty = format!("{name}.sty");
            let cls = format!("{name}.cls");
            if resolver.read(&sty).is_some() {
                queue.push((sty, 0));
            } else if resolver.read(&cls).is_some() {
                queue.push((cls, 0));
            }
        }
        queue.sort();
        while let Some((file, depth)) = queue.pop() {
            if depth > MAX_PACKAGE_DEPTH || !visited.insert(file.clone()) {
                continue;
            }
            let Some(text) = resolver.read(&file) else {
                continue;
            };
            let package = file
                .strip_suffix(".sty")
                .or_else(|| file.strip_suffix(".cls"))
                .unwrap_or(&file)
                .to_string();
            let scanned = {
                let mut cache = DEFINITION_CACHE
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let map = cache.get_or_insert_with(HashMap::new);
                if let Some(definitions) = map.get(&file) {
                    definitions.clone()
                } else {
                    let definitions = knowledge::scan_definitions(&text, &package);
                    map.insert(file.clone(), definitions.clone());
                    definitions
                }
            };
            definitions.extend(scanned);
            let mut required = Vec::new();
            collect_required(&text, &mut required);
            for name in required {
                let child = if resolver.read(&format!("{name}.sty")).is_some() {
                    format!("{name}.sty")
                } else {
                    format!("{name}.cls")
                };
                queue.push((child, depth + 1));
            }
        }

        index.add_definitions(definitions);
        index.packages.splice(0..0, packages);
        index.packages = sorted_unique(index.packages);
        let _ = bib_paths;
        index
    }

    /// Walk `root` and build the index from everything in it.
    pub fn build(root: Option<&Path>, active: Option<(&Path, &str)>) -> Self {
        let mut sources = Vec::new();
        let mut names = Vec::new();
        if let Some(root) = root {
            collect_project_sources(root, &mut sources, &mut names);
            names = names
                .iter()
                .map(|name| relative_to(root, Path::new(name)))
                .collect();
        }
        if let Some((path, text)) = active {
            let name = path.to_string_lossy().to_string();
            let relative = root.map_or_else(|| name.clone(), |root| relative_to(root, path));
            if let Some(existing) = sources.iter_mut().find(|(other, _)| other == &name) {
                existing.1 = text.to_string();
            } else {
                sources.push((name, text.to_string()));
            }
            if !names.contains(&relative) {
                names.push(relative);
            }
        }
        let resolver = SystemResolver::new(root);
        Self::from_sources(&sources, &names, &resolver)
    }

    fn add_definitions(&mut self, definitions: Vec<Definition>) {
        let mut commands: HashMap<String, Definition> = self
            .commands
            .iter()
            .map(|definition| (definition.name.clone(), definition.clone()))
            .collect();
        let mut environments: HashMap<String, Definition> = self
            .environments
            .iter()
            .map(|definition| (definition.name.clone(), definition.clone()))
            .collect();
        for definition in definitions {
            match definition.kind {
                Kind::Command => {
                    commands.insert(definition.name.clone(), definition);
                }
                Kind::Environment => {
                    environments.insert(definition.name.clone(), definition);
                }
            }
        }
        self.commands = commands.into_values().collect();
        self.environments = environments.into_values().collect();
        self.commands
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.environments
            .sort_by(|left, right| left.name.cmp(&right.name));
    }
}

fn relative_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn stem_of(name: &str) -> String {
    let mut text = name.replace('\\', "/");
    if let Some((_, ext)) = text.rsplit_once('.') {
        if ext.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            let keep = text.len() - ext.len() - 1;
            text.truncate(keep);
        }
    }
    text
}

fn sorted_unique(mut values: Vec<String>) -> Vec<String> {
    values.retain(|value| !value.is_empty());
    values.sort();
    values.dedup();
    values
}

fn collect_project_sources(
    root: &Path,
    sources: &mut Vec<(String, String)>,
    names: &mut Vec<String>,
) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if sources.len() >= MAX_PROJECT_FILES {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.is_dir() {
                if !SKIP_DIRS.contains(&name) && !name.starts_with('.') {
                    stack.push(path);
                }
                continue;
            }
            let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
                continue;
            };
            let ext = ext.to_ascii_lowercase();
            let wanted = ext == "tex"
                || ext == "bib"
                || IMAGE_EXTENSIONS.contains(&ext.as_str())
                || matches!(ext.as_str(), "sty" | "cls");
            if !wanted {
                continue;
            }
            if entry
                .metadata()
                .is_ok_and(|meta| meta.len() > MAX_PROJECT_BYTES)
            {
                continue;
            }
            let name = path.to_string_lossy().to_string();
            names.push(name.clone());
            if matches!(ext.as_str(), "tex" | "bib") {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    sources.push((name, text));
                }
            }
        }
    }
}

/// Count control words in a project source, ignoring comments.
fn count_commands(text: &str, usage: &mut HashMap<String, u32>) {
    let plain = strip_comments(text);
    let bytes = plain.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
            end += 1;
        }
        if end > start {
            let name = &plain[start..end];
            if !name.contains('@') {
                *usage.entry(name.to_string()).or_insert(0) += 1;
            }
        }
        i = end.max(i + 1);
    }
}

/// Package and class names loaded by a document.
fn collect_loaded(text: &str, packages: &mut Vec<String>) {
    for command in ["usepackage", "RequirePackage", "documentclass", "LoadClass"] {
        for argument in arguments_of(text, command) {
            for name in argument.split(',') {
                let name = name.trim();
                if !name.is_empty() {
                    packages.push(name.to_string());
                }
            }
        }
    }
}

fn collect_required(text: &str, packages: &mut Vec<String>) {
    collect_loaded(text, packages);
}

fn arguments_of(text: &str, command: &str) -> Vec<String> {
    let plain = strip_comments(text);
    let mut out = Vec::new();
    let needle = format!("\\{command}");
    let mut from = 0;
    while let Some(offset) = plain[from..].find(&needle) {
        let mut i = from + offset + needle.len();
        let bytes = plain.as_bytes();
        if bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
            from = i;
            continue;
        }
        i = skip_space(&plain, i);
        // Optional arguments, with one level of brace nesting inside.
        while plain.as_bytes().get(i) == Some(&b'[') {
            match group_at(&plain, i, b'[', b']') {
                Some((_, after)) => i = skip_space(&plain, after),
                None => break,
            }
        }
        if plain.as_bytes().get(i) == Some(&b'{') {
            if let Some((argument, after)) = group_at(&plain, i, b'{', b'}') {
                out.push(argument);
                i = after;
            }
        }
        from = i.max(from + 1);
    }
    out
}

fn collect_labels(text: &str, labels: &mut Vec<String>) {
    for label in arguments_of(text, "label") {
        let label = label.trim();
        if !label.is_empty() {
            labels.push(label.to_string());
        }
    }
}

fn collect_bibitems(text: &str, citations: &mut Vec<String>) {
    for key in arguments_of(text, "bibitem") {
        let key = key.trim();
        if !key.is_empty() {
            citations.push(key.to_string());
        }
    }
}

/// BibTeX keys, from `@article{key,` and `@book(key,`.
fn read_bib_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '@' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && chars[j].is_ascii_alphabetic() {
            j += 1;
        }
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        if !matches!(chars.get(j), Some('{' | '(')) {
            i += 1;
            continue;
        }
        j += 1;
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        let start = j;
        while j < chars.len() && !matches!(chars[j], ',' | '}' | ')' | '\n') {
            j += 1;
        }
        let key: String = chars[start..j].iter().collect();
        let key = key.trim().to_string();
        if !key.is_empty() && chars.get(j) == Some(&',') {
            keys.push(key);
        }
        i = j;
    }
    keys
}

fn skip_space(text: &str, mut i: usize) -> usize {
    let bytes = text.as_bytes();
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    i
}

fn group_at(text: &str, start: usize, open: u8, close: u8) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&open) {
        return None;
    }
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            byte if byte == open => depth += 1,
            byte if byte == close => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[start + 1..i].to_string(), i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut slashes = 0usize;
    let mut in_comment = false;
    for ch in text.chars() {
        if ch == '\n' {
            in_comment = false;
            out.push(ch);
            slashes = 0;
            continue;
        }
        if in_comment {
            continue;
        }
        if ch == '%' && slashes.is_multiple_of(2) {
            in_comment = true;
            continue;
        }
        if ch == '\\' {
            slashes += 1;
        } else {
            slashes = 0;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Memory(HashMap<&'static str, &'static str>);

    impl Resolve for Memory {
        fn read(&self, name: &str) -> Option<String> {
            self.0.get(name).map(|text| (*text).to_string())
        }
    }

    #[test]
    fn embeds_the_kernel_and_package_names() {
        let index = CompletionIndex::baseline();
        assert!(index.commands.iter().any(|entry| entry.name == "frac"));
        assert!(index.packages.iter().any(|name| name == "amsmath"));
        assert!(index.bib_styles.iter().any(|name| name == "plain"));
    }

    #[test]
    fn counts_command_usage_and_loaded_packages() {
        let source =
            "\\documentclass{article}\n\\usepackage{amsmath}\n\\frac{1}{2} + \\frac{3}{4}\n";
        let index = CompletionIndex::from_sources(
            &[("paper.tex".to_string(), source.to_string())],
            &[],
            &Memory(HashMap::new()),
        );
        assert_eq!(index.usage.get("frac").copied(), Some(2));
        assert!(index.loaded.contains("article"));
        assert!(index.loaded.contains("amsmath"));
    }

    #[test]
    fn project_definitions_and_labels_are_indexed() {
        let source = "\\newcommand{\\vect}[1]{\\mathbf{#1}}\n\\label{sec:intro}\n";
        let index = CompletionIndex::from_sources(
            &[("paper.tex".to_string(), source.to_string())],
            &[],
            &Memory(HashMap::new()),
        );
        assert!(index.commands.iter().any(|entry| entry.name == "vect"));
        assert!(index.labels.contains(&"sec:intro".to_string()));
    }

    #[test]
    fn loaded_packages_are_scanned() {
        let mut files = HashMap::new();
        files.insert(
            "mypkg.sty",
            "\\newcommand{\\specialcmd}[2]{#1#2}\n\\RequirePackage{other}\n",
        );
        files.insert("other.sty", "\\newenvironment{specialenv}{}{}\n");
        let index = CompletionIndex::from_sources(
            &[(
                "paper.tex".to_string(),
                "\\documentclass{article}\\usepackage{mypkg}\n".to_string(),
            )],
            &[],
            &Memory(files),
        );
        assert!(index
            .commands
            .iter()
            .any(|entry| entry.name == "specialcmd"));
        assert!(index
            .environments
            .iter()
            .any(|entry| entry.name == "specialenv"));
    }

    #[test]
    fn bib_keys_come_from_the_database() {
        let source =
            "@article{knuth1984,\n title={Literate Programming}}\n@book(lamport, title={})\n";
        let index = CompletionIndex::from_sources(
            &[("refs.bib".to_string(), source.to_string())],
            &[],
            &Memory(HashMap::new()),
        );
        assert!(index.citations.contains(&"knuth1984".to_string()));
        assert!(index.citations.contains(&"lamport".to_string()));
    }

    #[test]
    fn project_commands_win_over_the_baseline() {
        let source = "\\renewcommand{\\frac}[1]{#1}\n";
        let index = CompletionIndex::from_sources(
            &[("paper.tex".to_string(), source.to_string())],
            &[],
            &Memory(HashMap::new()),
        );
        let frac = index
            .commands
            .iter()
            .find(|entry| entry.name == "frac")
            .unwrap();
        assert_eq!((frac.mandatory, frac.optional), (1, 0));
    }
    #[test]
    #[ignore = "reads the local TeX installation"]
    fn indexes_a_real_project() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/paper");
        let index = CompletionIndex::build(Some(&root), None);
        assert!(index
            .files
            .iter()
            .any(|file| file.contains("01-introduction")));
        assert!(index.labels.iter().any(|label| label.starts_with("sec:")));
        assert!(index
            .commands
            .iter()
            .any(|entry| entry.name == "newtheorem"));
    }
}
