// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! A light outline scanner for sections, floats, equations and labels.
//! It reads text only; it does not build an AST.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineKind {
    Part,
    Chapter,
    Section,
    Subsection,
    Subsubsection,
    Figure,
    Table,
    Equation,
    Label,
}

impl OutlineKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Part => "Part",
            Self::Chapter => "Chapter",
            Self::Section => "Section",
            Self::Subsection => "Subsection",
            Self::Subsubsection => "Subsubsection",
            Self::Figure => "Figure",
            Self::Table => "Table",
            Self::Equation => "Equation",
            Self::Label => "Label",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub file: PathBuf,
    pub line: usize,
    pub level: usize,
    pub title: String,
    pub kind: OutlineKind,
}

pub fn scan_files(files: &[PathBuf]) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    for file in files {
        if let Ok(text) = std::fs::read_to_string(file) {
            items.extend(scan(file, &text));
        }
    }
    items
}

pub fn scan(file: &Path, text: &str) -> Vec<OutlineItem> {
    let lines: Vec<&str> = text.lines().collect();
    let mut items = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('%') {
            continue;
        }
        if let Some((kind, level, title)) = heading(trimmed) {
            items.push(OutlineItem {
                file: file.to_path_buf(),
                line: index,
                level,
                title,
                kind,
            });
            continue;
        }
        if let Some(kind) = float(trimmed) {
            let title = caption(&lines, index).unwrap_or_else(|| kind.label().to_string());
            items.push(OutlineItem {
                file: file.to_path_buf(),
                line: index,
                level: 5,
                title,
                kind,
            });
            continue;
        }
        if let Some(label) = label(trimmed) {
            items.push(OutlineItem {
                file: file.to_path_buf(),
                line: index,
                level: 6,
                title: label,
                kind: OutlineKind::Label,
            });
        }
    }
    items
}

fn heading(line: &str) -> Option<(OutlineKind, usize, String)> {
    for (command, kind, level) in [
        ("\\part", OutlineKind::Part, 0),
        ("\\chapter", OutlineKind::Chapter, 1),
        ("\\section", OutlineKind::Section, 2),
        ("\\subsection", OutlineKind::Subsection, 3),
        ("\\subsubsection", OutlineKind::Subsubsection, 4),
    ] {
        if let Some(title) = command_argument(line, command) {
            return Some((kind, level, title));
        }
    }
    None
}

fn float(line: &str) -> Option<OutlineKind> {
    if line.starts_with("\\begin{figure") {
        Some(OutlineKind::Figure)
    } else if line.starts_with("\\begin{table") {
        Some(OutlineKind::Table)
    } else if line.starts_with("\\begin{equation")
        || line.starts_with("\\begin{align")
        || line.starts_with("\\begin{displaymath")
        || line.starts_with("\\[")
    {
        Some(OutlineKind::Equation)
    } else {
        None
    }
}

fn caption(lines: &[&str], start: usize) -> Option<String> {
    for line in lines.iter().skip(start).take(8) {
        if let Some(title) = command_argument(line.trim_start(), "\\caption") {
            return Some(title);
        }
    }
    None
}

fn label(line: &str) -> Option<String> {
    command_argument(line, "\\label")
}

fn command_argument(line: &str, command: &str) -> Option<String> {
    let rest = line.strip_prefix(command)?;
    let rest = rest.strip_prefix('*').unwrap_or(rest);
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('{')?;
    let mut depth = 1usize;
    let mut title = String::new();
    for ch in rest.chars() {
        match ch {
            '{' => {
                depth += 1;
                title.push(ch);
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(title.trim().to_string());
                }
                title.push(ch);
            }
            _ => title.push(ch),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
\\section{Introduction}
Text.
\\subsection{Method}
\\begin{figure}
\\caption{The loop}
\\label{fig:loop}
\\end{figure}
\\begin{equation}
x = 1
\\end{equation}
";

    #[test]
    fn scans_headings_floats_and_labels() {
        let items = scan(Path::new("/tmp/paper.tex"), SAMPLE);
        let titles: Vec<&str> = items.iter().map(|item| item.title.as_str()).collect();
        assert!(titles.contains(&"Introduction"));
        assert!(titles.contains(&"Method"));
        assert!(titles.contains(&"The loop"));
        assert!(titles.contains(&"fig:loop"));
        assert!(titles.contains(&"Equation"));
    }

    #[test]
    fn ignores_commented_headings() {
        let items = scan(Path::new("/tmp/paper.tex"), "% \\section{Hidden}\n");
        assert!(items.is_empty());
    }
}
