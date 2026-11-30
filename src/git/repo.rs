// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Status, diff, gutter, log and blame for the Git tab. Everything runs on the
//! Git worker thread and shells out; nothing links libgit2.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStatus {
    pub path: PathBuf,
    pub index: char,
    pub worktree: char,
}

impl FileStatus {
    /// The marker shown in the tree and the Git tab.
    pub fn marker(&self) -> char {
        for status in [self.worktree, self.index] {
            if status != '.' && status != ' ' {
                return match status {
                    'A' => 'A',
                    'D' => 'D',
                    'R' => 'R',
                    'C' => 'C',
                    'U' => 'U',
                    '?' => '?',
                    '!' => '!',
                    'M' => 'M',
                    'T' => 'T',
                    other => other,
                };
            }
        }
        ' '
    }

    pub fn untracked(&self) -> bool {
        self.index == '?' || self.worktree == '?'
    }
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub repo: PathBuf,
    pub branch: String,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<FileStatus>,
}

impl Status {
    pub fn marker_for(&self, path: &Path) -> Option<char> {
        self.files
            .iter()
            .find(|file| file.path == path)
            .map(FileStatus::marker)
    }
}

pub struct Repo {
    root: PathBuf,
}

impl Repo {
    pub fn discover(path: &Path) -> Result<Self, String> {
        let output = git(path, ["rev-parse", "--show-toplevel"])?;
        let root = output.trim();
        if root.is_empty() {
            return Err("not a git repository".to_string());
        }
        Ok(Self {
            root: PathBuf::from(root),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn status(&self) -> Result<Status, String> {
        let output = self.git(["status", "--porcelain=v2", "--branch"])?;
        Ok(parse_status(&output, &self.root))
    }

    pub fn diff(&self, path: &Path) -> Result<String, String> {
        let relative = relative(&self.root, path);
        self.git(["diff", "--no-color", "HEAD", "--", &relative])
    }

    /// Added, changed and deleted lines against `HEAD`, keyed by 1-based line.
    pub fn gutter(&self, path: &Path) -> Result<HashMap<usize, char>, String> {
        let relative = relative(&self.root, path);
        let output = self.git(["diff", "--no-color", "-U0", "HEAD", "--", &relative])?;
        Ok(parse_gutter(&output))
    }

    pub fn diff_untracked(&self, path: &Path) -> Result<String, String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["diff", "--no-color", "--no-index", "--", "/dev/null"])
            .arg(path)
            .output()
            .map_err(|error| format!("git: {error}"))?;
        if output.status.success() || output.status.code() == Some(1) {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    }

    pub fn log(&self, path: Option<&Path>, limit: usize) -> Result<Vec<String>, String> {
        let count = format!("-n{limit}");
        let mut args: Vec<&str> = vec!["log", "--oneline", "--no-color", &count];
        let file_path: String;
        if let Some(path) = path {
            file_path = relative(&self.root, path);
            args.push("--");
            args.push(&file_path);
        }
        let output = self.git(args)?;
        Ok(output.lines().map(str::to_string).collect())
    }

    pub fn blame(&self, path: &Path) -> Result<Vec<String>, String> {
        let relative = relative(&self.root, path);
        let output = self.git(["blame", "--line-porcelain", "--", &relative])?;
        Ok(parse_blame(&output))
    }

    pub fn stage(&self, paths: &[PathBuf]) -> Result<(), String> {
        let mut args = vec!["add".to_string(), "--".to_string()];
        args.extend(paths.iter().map(|path| relative(&self.root, path)));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.git(args).map(|_| ())
    }

    pub fn stage_all(&self) -> Result<(), String> {
        self.git(["add", "-A"]).map(|_| ())
    }

    pub fn unstage(&self, paths: &[PathBuf]) -> Result<(), String> {
        let mut args = vec!["reset".to_string(), "HEAD".to_string(), "--".to_string()];
        args.extend(paths.iter().map(|path| relative(&self.root, path)));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.git(args).map(|_| ())
    }

    pub fn commit(&self, message: &str) -> Result<String, String> {
        self.git(["commit", "-m", message])
    }

    fn git<'a>(&self, args: impl IntoIterator<Item = &'a str>) -> Result<String, String> {
        git(&self.root, args)
    }
}

fn git<'a>(root: &Path, args: impl IntoIterator<Item = &'a str>) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| format!("git: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let error = String::from_utf8_lossy(&output.stderr);
        let error = error.trim();
        Err(if error.is_empty() {
            format!("git exited with {}", output.status)
        } else {
            error.to_string()
        })
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

pub fn parse_status(text: &str, repo: &Path) -> Status {
    let mut status = Status {
        repo: repo.to_path_buf(),
        branch: "detached".to_string(),
        ..Status::default()
    };
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            status.branch = head.trim().to_string();
            continue;
        }
        if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut parts = ab.split_whitespace();
            if let Some(ahead) = parts.next().and_then(|value| value.strip_prefix('+')) {
                status.ahead = ahead.parse().unwrap_or(0);
            }
            if let Some(behind) = parts.next().and_then(|value| value.strip_prefix('-')) {
                status.behind = behind.parse().unwrap_or(0);
            }
            continue;
        }
        if let Some(path) = line.strip_prefix("? ") {
            status.files.push(FileStatus {
                path: repo.join(unquote(path)),
                index: '?',
                worktree: '?',
            });
            continue;
        }
        if line.starts_with("! ") {
            continue;
        }
        if line.starts_with("1 ") {
            let parts: Vec<&str> = line.splitn(9, ' ').collect();
            if parts.len() >= 9 {
                let xy = parts[1].as_bytes();
                if xy.len() >= 2 {
                    let path = parts[8].split('\t').next().unwrap_or(parts[8]);
                    status.files.push(FileStatus {
                        path: repo.join(unquote(path)),
                        index: char::from(xy[0]),
                        worktree: char::from(xy[1]),
                    });
                }
            }
            continue;
        }
        if line.starts_with("2 ") {
            let parts: Vec<&str> = line.splitn(10, ' ').collect();
            if parts.len() >= 10 {
                let xy = parts[1].as_bytes();
                if xy.len() >= 2 {
                    let path = parts[9].split('\t').next().unwrap_or(parts[9]);
                    status.files.push(FileStatus {
                        path: repo.join(unquote(path)),
                        index: char::from(xy[0]),
                        worktree: char::from(xy[1]),
                    });
                }
            }
            continue;
        }
        if line.starts_with("u ") {
            let parts: Vec<&str> = line.splitn(11, ' ').collect();
            if parts.len() >= 11 {
                let xy = parts[1].as_bytes();
                if xy.len() >= 2 {
                    status.files.push(FileStatus {
                        path: repo.join(unquote(parts[10])),
                        index: char::from(xy[0]),
                        worktree: char::from(xy[1]),
                    });
                }
            }
        }
    }
    status
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
        value[1..value.len() - 1].replace("\\\"", "\"")
    } else {
        value.to_string()
    }
}

pub fn parse_gutter(diff: &str) -> HashMap<usize, char> {
    let mut signs = HashMap::new();
    let mut line = 0usize;
    let mut in_hunk = false;
    for text in diff.lines() {
        if text.starts_with("@@") {
            line = hunk_start(text).unwrap_or(0);
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if text.starts_with('+') && !text.starts_with("+++") {
            signs.insert(line.max(1), '+');
            line += 1;
        } else if text.starts_with('-') && !text.starts_with("---") {
            signs.entry(line.max(1)).or_insert('~');
        } else if !text.starts_with('\\') {
            line += 1;
        }
    }
    signs
}

fn hunk_start(header: &str) -> Option<usize> {
    let plus = header.split('+').nth(1)?;
    let start = plus.split(',').next()?.split(' ').next()?;
    start.parse().ok()
}

pub fn parse_blame(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut author = String::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("author ") {
            author = value.to_string();
        } else if let Some(source) = line.strip_prefix('\t') {
            if author.is_empty() {
                lines.push(source.to_string());
            } else {
                lines.push(format!("{author:<20} {source}"));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_and_files() {
        let text = "\
# branch.oid 1234
# branch.head main
# branch.ab +2 -1
1 .M N... 100644 100644 100644 aaaa bbbb paper.tex
? new.tex
";
        let status = parse_status(text, Path::new("/repo"));
        assert_eq!(status.branch, "main");
        assert_eq!(status.ahead, 2);
        assert_eq!(status.behind, 1);
        assert_eq!(status.files.len(), 2);
        assert_eq!(status.files[0].path, PathBuf::from("/repo/paper.tex"));
        assert_eq!(status.files[0].marker(), 'M');
        assert_eq!(status.files[1].marker(), '?');
    }

    #[test]
    fn parses_gutter_hunks() {
        let diff = "\
@@ -1,2 +1,3 @@
-old
+new
+more
 context
";
        let signs = parse_gutter(diff);
        assert_eq!(signs.get(&1), Some(&'+'));
        assert_eq!(signs.get(&2), Some(&'+'));
    }

    #[test]
    fn parses_blame_source_lines() {
        let text = "abc 1 1 1\nauthor Name\n\tline one\nabcdef 2 2\nauthor Name\n\tline two\n";
        let lines = parse_blame(text);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("line one"));
        assert!(lines[0].starts_with("Name"));
    }

    #[test]
    fn status_gutter_stage_and_commit_work_on_a_real_repository() {
        let available = Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success());
        if !available {
            return;
        }
        let root = std::env::temp_dir().join(format!("mut-repo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("paper.tex");
        std::fs::write(&file, "one\n").unwrap();
        let init = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap();
        assert!(init.success());
        let add = Command::new("git")
            .arg("-C")
            .arg(&root)
            .arg("add")
            .arg("-A")
            .status()
            .unwrap();
        assert!(add.success());
        let commit = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-q",
                "-m",
                "init",
            ])
            .status()
            .unwrap();
        assert!(commit.success());

        let repo = Repo::discover(&root).unwrap();
        assert_eq!(repo.root(), root.canonicalize().unwrap_or(root.clone()));
        std::fs::write(&file, "one\ntwo\n").unwrap();

        let status = repo.status().unwrap();
        assert_eq!(status.branch, "main");
        assert!(status
            .files
            .iter()
            .any(|entry| entry.path.ends_with("paper.tex") && entry.worktree == 'M'));

        let signs = repo.gutter(&file).unwrap();
        assert!(signs.values().any(|sign| *sign == '+'));

        repo.stage(std::slice::from_ref(&file)).unwrap();
        let status = repo.status().unwrap();
        assert!(status
            .files
            .iter()
            .any(|entry| entry.path.ends_with("paper.tex") && entry.index == 'M'));

        let message = repo.commit("Second commit").unwrap();
        assert!(message.contains("Second commit"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
