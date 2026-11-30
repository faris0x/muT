// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Integration tests for the project layout, the checker and the commands.

use std::path::{Path, PathBuf};
use std::process::Command;

use r#mut::git;
use r#mut::project::{self, Severity};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/project")
}

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "mut-project-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Copy the fixture into a fresh directory and commit it.
fn committed_project(name: &str) -> Option<PathBuf> {
    if !git_available() {
        return None;
    }
    let root = scratch(name);
    copy_dir(&fixture(), &root);
    git::init(&root).unwrap();
    git::set_identity(&root, "Test", "test@example.com").unwrap();
    git::commit_initial(&root).unwrap();
    Some(root)
}

fn rules(root: &Path) -> Vec<&'static str> {
    project::check(root)
        .issues
        .iter()
        .map(|issue| issue.rule)
        .collect()
}

#[test]
fn the_fixture_passes_the_check() {
    let Some(root) = committed_project("valid") else {
        eprintln!("skipped: git is not available");
        return;
    };
    let report = project::check(&root);
    let errors: Vec<_> = report
        .issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_orphan_is_reported_even_without_git() {
    let root = scratch("orphan");
    copy_dir(&fixture(), &root);
    std::fs::write(root.join("sections/03-orphan.tex"), "Nobody includes me.\n").unwrap();
    let report = project::check(&root);
    let rules: Vec<_> = report.issues.iter().map(|issue| issue.rule).collect();
    assert!(rules.contains(&"include.orphan"), "{rules:?}");
    assert!(rules.contains(&"root.repo"), "{rules:?}");
    let orphan = report
        .issues
        .iter()
        .find(|issue| issue.rule == "include.orphan")
        .unwrap();
    assert!(orphan
        .path
        .as_ref()
        .is_some_and(|path| path.ends_with("03-orphan.tex")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_untracked_reference_fails() {
    let Some(root) = committed_project("untracked") else {
        eprintln!("skipped: git is not available");
        return;
    };
    std::fs::write(root.join("sections/03-extra.tex"), "Extra.\n").unwrap();
    let main = std::fs::read_to_string(root.join("main.tex")).unwrap();
    std::fs::write(
        root.join("main.tex"),
        main.replace(
            "\\input{sections/02-method}",
            "\\input{sections/02-method}\n\\input{sections/03-extra}",
        ),
    )
    .unwrap();
    assert!(rules(&root).contains(&"git.tracked"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_tracked_generated_file_fails() {
    let Some(root) = committed_project("generated") else {
        eprintln!("skipped: git is not available");
        return;
    };
    std::fs::create_dir_all(root.join("build")).unwrap();
    std::fs::write(root.join("build/main.pdf"), "not a pdf").unwrap();
    let status = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["add", "-f", "build/main.pdf"])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(rules(&root).contains(&"generated.tracked"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_parent_repository_is_rejected() {
    if !git_available() {
        eprintln!("skipped: git is not available");
        return;
    }
    let parent = scratch("parent");
    git::init(&parent).unwrap();
    let root = parent.join("paper");
    copy_dir(&fixture(), &root);
    let report = project::check(&root);
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.rule == "root.repo")
        .expect("root.repo");
    assert!(issue.message.contains("repository"), "{}", issue.message);
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn the_ignore_file_must_cover_the_build_directory() {
    let Some(root) = committed_project("ignore") else {
        eprintln!("skipped: git is not available");
        return;
    };
    std::fs::write(root.join(".gitignore"), "*.aux\n").unwrap();
    let status = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["add", ".gitignore"])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(rules(&root).contains(&"generated.ignore"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn check_exit_codes_follow_the_errors() {
    let Some(root) = committed_project("exit") else {
        eprintln!("skipped: git is not available");
        return;
    };
    assert_eq!(r#mut::run::check(Some(root.clone())), 0);
    std::fs::write(root.join("sections/03-orphan.tex"), "Nobody.\n").unwrap();
    assert_eq!(r#mut::run::check(Some(root.clone())), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn init_scaffolds_a_project_that_passes_the_check() {
    let root = scratch("init");
    let project = root.join("paper");
    r#mut::project::scaffold::init(&project, true, None, None).unwrap();
    assert!(project.join("main.tex").is_file());
    assert!(!project.join("figures").exists());
    if git_available() {
        git::init(&project).unwrap();
        git::set_identity(&project, "Test", "test@example.com").unwrap();
        git::commit_initial(&project).unwrap();
        let report = project::check(&project);
        assert!(report.passed(), "{:?}", report.issues);
    }
    let _ = std::fs::remove_dir_all(&root);
}
