// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Rewrite path references after a rename.
//!
//! The scanner reads `.tex` files, ignores comments and verbatim blocks, and
//! changes only the argument of the commands that carry a path.

use std::path::{Path, PathBuf};

const SINGLE: [&str; 10] = [
    "input",
    "include",
    "subfile",
    "includegraphics",
    "includesvg",
    "bibliography",
    "addbibresource",
    "lstinputlisting",
    "verbatiminput",
    "usepackage",
];
const SKIP_DIRS: [&str; 6] = [".git", "build", "target", "node_modules", "out", ".cache"];

#[derive(Debug, Clone)]
pub struct Rewritten {
    pub path: PathBuf,
    pub before: String,
    pub after: String,
}

/// Plan every file whose references change when `from` becomes `to`.
pub fn plan(root: &Path, from: &Path, to: &Path) -> Vec<Rewritten> {
    let Ok(old) = from.strip_prefix(root) else {
        return Vec::new();
    };
    let Ok(new) = to.strip_prefix(root) else {
        return Vec::new();
    };
    let old = slash(old);
    let new = slash(new);
    let is_dir = from.is_dir();
    let mut out = Vec::new();
    for path in tex_files(root) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let after = rewrite(&text, &old, &new, is_dir);
        if after != text {
            out.push(Rewritten {
                path,
                before: text,
                after,
            });
        }
    }
    out
}

fn tex_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| SKIP_DIRS.contains(&name) || name.starts_with('.'));
                if !skip {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().is_some_and(|extension| extension == "tex") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Rewrite the references in one document.
pub fn rewrite(text: &str, old: &str, new: &str, is_dir: bool) -> String {
    let bytes = text.as_bytes();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0;
    let mut verbatim: Option<String> = None;
    while i < bytes.len() {
        if let Some(environment) = &verbatim {
            let needle = format!("\\end{{{environment}}}");
            if let Some(offset) = text[i..].find(&needle) {
                i += offset + needle.len();
                verbatim = None;
                continue;
            }
            break;
        }
        match bytes[i] {
            b'%' if !escaped(bytes, i) => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'\\' => {
                if let Some((name, after)) = control_word(text, i) {
                    if matches!(name.as_str(), "begin" | "end") {
                        if let Some((environment, after_group)) = group_at(text, after) {
                            let environment = environment.trim().to_string();
                            if name == "begin"
                                && matches!(
                                    environment.as_str(),
                                    "verbatim" | "verbatim*" | "lstlisting" | "minted" | "comment"
                                )
                            {
                                verbatim = Some(environment);
                            }
                            i = after_group;
                            continue;
                        }
                    }
                    if name == "inputminted" {
                        let (after_optional, _) = optional_args(text, after);
                        if let Some((_, after_first)) = group_at(text, after_optional) {
                            if let Some((argument, after_second)) = group_at(text, after_first) {
                                if let Some(replacement) =
                                    argument_rewrite(&argument, old, new, is_dir)
                                {
                                    let start = after_first
                                        + text[after_first..]
                                            .find('{')
                                            .map_or(0, |offset| offset + 1);
                                    edits.push((start, start + argument.len(), replacement));
                                }
                                i = after_second;
                                continue;
                            }
                        }
                    }
                    if SINGLE.contains(&name.as_str()) {
                        let (after_optional, _) = optional_args(text, after);
                        if let Some((argument, after_group)) = group_at(text, after_optional) {
                            if let Some(replacement) = argument_rewrite(&argument, old, new, is_dir)
                            {
                                let start = after_optional
                                    + text[after_optional..]
                                        .find('{')
                                        .map_or(0, |offset| offset + 1);
                                edits.push((start, start + argument.len(), replacement));
                            }
                            i = after_group;
                            continue;
                        }
                    }
                    i = after;
                    continue;
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    let mut out = text.to_string();
    edits.sort_by_key(|(start, _, _)| *start);
    for (start, end, replacement) in edits.into_iter().rev() {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &replacement);
        }
    }
    out
}

fn argument_rewrite(argument: &str, old: &str, new: &str, is_dir: bool) -> Option<String> {
    if argument.contains(',') {
        let mut changed = false;
        let parts: Vec<String> = argument
            .split(',')
            .map(|part| {
                let trimmed = part.trim();
                if let Some(replacement) = one_path(trimmed, old, new, is_dir) {
                    changed = true;
                    replacement
                } else {
                    part.to_string()
                }
            })
            .collect();
        return changed.then(|| parts.join(","));
    }
    one_path(argument.trim(), old, new, is_dir)
}

fn one_path(argument: &str, old: &str, new: &str, is_dir: bool) -> Option<String> {
    let value = argument.trim();
    let value = value.strip_prefix("./").unwrap_or(value);
    let old = old.strip_prefix("./").unwrap_or(old);
    let new = new.strip_prefix("./").unwrap_or(new);
    if is_dir {
        if value == old {
            return Some(new.to_string());
        }
        let prefix = format!("{old}/");
        return value
            .strip_prefix(&prefix)
            .map(|rest| format!("{new}/{rest}"));
    }
    if value == old {
        return Some(new.to_string());
    }
    let old_stem = old.rsplit_once('.').map_or(old, |(stem, _)| stem);
    let new_stem = new.rsplit_once('.').map_or(new, |(stem, _)| stem);
    if value == old_stem {
        return Some(new_stem.to_string());
    }
    None
}

fn control_word(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'@') {
        i += 1;
    }
    (i > start + 1).then(|| (text[start + 1..i].to_string(), i))
}

fn optional_args(text: &str, start: usize) -> (usize, usize) {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if bytes.get(i) == Some(&b'*') {
            i += 1;
            continue;
        }
        if bytes.get(i) != Some(&b'[') {
            break;
        }
        let Some((_, after)) = group_at_delim(text, i, b'[', b']') else {
            break;
        };
        i = after;
    }
    (i, i)
}

fn group_at(text: &str, start: usize) -> Option<(String, usize)> {
    let mut i = start;
    while i < text.len() && text.as_bytes()[i].is_ascii_whitespace() {
        i += 1;
    }
    if text.as_bytes().get(i) != Some(&b'{') {
        return None;
    }
    group_at_delim(text, i, b'{', b'}')
}

fn group_at_delim(text: &str, start: usize, open: u8, close: u8) -> Option<(String, usize)> {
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

fn escaped(bytes: &[u8], index: usize) -> bool {
    let mut count = 0;
    let mut i = index;
    while i > 0 && bytes[i - 1] == b'\\' {
        count += 1;
        i -= 1;
    }
    count % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_input_and_graphics() {
        let text = "\\input{sections/old}\n\\includegraphics[width=1cm]{figures/old}\n";
        let out = rewrite(text, "sections/old.tex", "sections/new.tex", false);
        assert!(out.contains("\\input{sections/new}"));
        assert!(!out.contains("figures/new"), "unrelated path changed");
        let out = rewrite(text, "figures/old.png", "figures/new.png", false);
        assert!(out.contains("\\includegraphics[width=1cm]{figures/new}"));
    }

    #[test]
    fn rewrites_directory_prefixes() {
        let text = "\\input{sections/old/a}\n\\input{sections/older/b}\n";
        let out = rewrite(text, "sections/old", "chapters/new", true);
        assert!(out.contains("\\input{chapters/new/a}"));
        assert!(out.contains("sections/older/b"));
    }

    #[test]
    fn ignores_comments_and_verbatim() {
        let text =
            "% \\input{sections/old}\n\\begin{verbatim}\n\\input{sections/old}\n\\end{verbatim}\n";
        let out = rewrite(text, "sections/old.tex", "sections/new.tex", false);
        assert_eq!(out, text);
    }

    #[test]
    fn rewrites_lists() {
        let text = "\\bibliography{bib/old,bib/other}\n";
        let out = rewrite(text, "bib/old.bib", "bib/new.bib", false);
        assert!(out.contains("bib/new,bib/other"));
    }

    #[test]
    fn plans_project_files() {
        let dir = std::env::temp_dir().join(format!("mut-refs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sections")).unwrap();
        std::fs::write(dir.join("main.tex"), "\\input{sections/old}\n").unwrap();
        std::fs::write(dir.join("sections/old.tex"), "x\n").unwrap();
        let plan = plan(
            &dir,
            &dir.join("sections/old.tex"),
            &dir.join("sections/new.tex"),
        );
        assert_eq!(plan.len(), 1);
        assert!(plan[0].after.contains("sections/new"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
