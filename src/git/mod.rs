// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Version control through the external `git` executable.
//!
//! μT never embeds Git. Everything here shells out, and every failure is
//! reported as a state rather than an error, so editing and building keep
//! working without it.

pub mod repo;

pub use repo::{FileStatus, Repo, Status};

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitState {
    /// Git exists and the project root is the repository root.
    Ready,
    /// Git exists, but there is no repository here.
    NoRepository,
    /// A repository was found above the project root.
    ParentRepository(PathBuf),
    /// No `git` executable.
    Missing,
}

impl GitState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Ready => "versioned".to_string(),
            Self::NoRepository => "no repository, `mut check` will fail".to_string(),
            Self::ParentRepository(parent) => {
                format!("inside the repository at {}", parent.display())
            }
            Self::Missing => "git is not installed, `mut check` will fail".to_string(),
        }
    }
}

pub fn detect(root: &Path) -> GitState {
    let Ok(output) = run(root, &["rev-parse", "--show-toplevel"]) else {
        return GitState::Missing;
    };
    if !output.status.success() {
        return GitState::NoRepository;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let top = PathBuf::from(text.trim());
    let top = top.canonicalize().unwrap_or(top);
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if top == root {
        GitState::Ready
    } else {
        GitState::ParentRepository(top)
    }
}

/// Every path in the index, relative to the repository root.
pub fn tracked(root: &Path) -> Result<HashSet<PathBuf>, String> {
    let output = run(root, &["ls-files", "-z"])?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(PathBuf::from)
        .collect())
}

/// Initialise a repository with `main` as the branch.
pub fn init(root: &Path) -> Result<(), String> {
    let output = run(root, &["init", "-b", "main"])?;
    if output.status.success() {
        return Ok(());
    }
    let output = run(root, &["init"])?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let output = run(root, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(())
}

/// The identity Git would use for a commit, if both halves are configured.
pub fn identity(root: &Path) -> Option<(String, String)> {
    let name = config_value(root, "user.name")?;
    let email = config_value(root, "user.email")?;
    Some((name, email))
}

fn config_value(root: &Path, key: &str) -> Option<String> {
    let output = run(root, &["config", "--get", key]).ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

/// Set the repository-local identity.
pub fn set_identity(root: &Path, name: &str, email: &str) -> Result<(), String> {
    for (key, value) in [("user.name", name), ("user.email", email)] {
        let output = run(root, &["config", "--local", key, value])?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
    }
    Ok(())
}

/// Stage everything and make the first commit.
pub fn commit_initial(root: &Path) -> Result<(), String> {
    let output = run(root, &["add", "-A"])?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    // Re-running `mut init` on a committed project leaves nothing staged.
    if run(root, &["diff", "--cached", "--quiet"])?
        .status
        .success()
    {
        return Ok(());
    }
    let output = run(root, &["commit", "-m", "Initial project"])?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(())
}

/// True when `relative` is ignored by the repository's ignore rules.
pub fn is_ignored(root: &Path, relative: &str) -> bool {
    run(root, &["check-ignore", "--no-index", "-q", "--", relative])
        .is_ok_and(|output| output.status.success())
}

fn run(root: &Path, arguments: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .output()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("mut-git-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn reports_a_missing_git_binary_as_missing() {
        let empty = std::env::temp_dir().join(format!("mut-git-empty-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&empty);
        if available() {
            assert!(matches!(detect(&empty), GitState::NoRepository));
        } else {
            assert_eq!(detect(&empty), GitState::Missing);
        }
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn detects_a_parent_repository() {
        if !available() {
            return;
        }
        let root = scratch("parent");
        init(&root).unwrap();
        let child = root.join("paper");
        std::fs::create_dir_all(&child).unwrap();
        match detect(&child) {
            GitState::ParentRepository(parent) => {
                assert_eq!(parent.canonicalize().unwrap(), root.canonicalize().unwrap());
            }
            other => panic!("expected a parent repository, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_a_ready_repository() {
        if !available() {
            return;
        }
        let root = scratch("ready");
        init(&root).unwrap();
        assert_eq!(detect(&root), GitState::Ready);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn committing_twice_keeps_one_commit() {
        if !available() {
            return;
        }
        let root = scratch("idempotent");
        std::fs::write(root.join("main.tex"), "hello\n").unwrap();
        init(&root).unwrap();
        set_identity(&root, "Test", "test@example.com").unwrap();
        commit_initial(&root).unwrap();
        commit_initial(&root).unwrap();
        let output = run(&root, &["rev-list", "--count", "HEAD"]).unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "1");
        let _ = std::fs::remove_dir_all(&root);
    }
}
