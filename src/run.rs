// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The non-interactive commands: `check`, `build` and `init`.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::project::{self, scaffold};
use crate::tex::{BuildRequest, Severity, TexBackend, TexSource};

/// Run `mut check`. Returns the process exit code: 0 clean, 1 errors, 2 usage.
pub fn check(path: Option<PathBuf>) -> i32 {
    let root = path.unwrap_or_else(|| PathBuf::from("."));
    let root = if root.is_file() {
        root.parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    } else {
        root
    };
    if !root.is_dir() {
        eprintln!("mut check: {} is not a directory", root.display());
        return 2;
    }
    let report = project::check(&root);
    for issue in &report.issues {
        print_issue(issue, &report.root);
    }
    let errors = report.errors();
    let warnings = report.warnings();
    if errors == 0 {
        println!("{errors} errors, {warnings} warnings");
        0
    } else {
        eprintln!("{errors} errors, {warnings} warnings");
        1
    }
}

fn print_issue(issue: &project::Issue, root: &Path) {
    let path = issue.path.as_ref().map_or_else(
        || ".".to_string(),
        |path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string()
        },
    );
    let line = issue
        .line
        .map_or_else(|| "-".to_string(), |line| line.to_string());
    let severity = match issue.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    println!(
        "{path}:{line}: {severity}: {}: {}",
        issue.rule, issue.message
    );
}

/// Run `mut build [entrypoint]`.
pub fn build(entrypoint: Option<String>) -> Result<(), String> {
    let root = std::env::current_dir().map_err(|error| error.to_string())?;
    let manifest = project::load_manifest(&root).map_err(|error| error.message())?;
    let name = match entrypoint {
        Some(name) => {
            let name = if name.to_ascii_lowercase().ends_with(".tex") {
                name
            } else {
                format!("{name}.tex")
            };
            if !manifest.entrypoints.contains(&name) {
                return Err(format!(
                    "`{name}` is not a declared entrypoint; declared: {}",
                    manifest.entrypoints.join(", ")
                ));
            }
            name
        }
        None => manifest.default.clone(),
    };
    let path = root.join(&name);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;

    let config = Config::load();
    let source = match config.tex.files.as_str() {
        "texlive" => TexSource::TexLive,
        _ => TexSource::Shelf,
    };
    let mut backend = crate::tex::embedded::PhitexBackend::with_source(source);
    let report = backend.build(&BuildRequest {
        path: path.clone(),
        text,
        files: Vec::new(),
        shell_escape: manifest.shell_escape,
        engine: manifest.engine,
    });

    for problem in &report.problems {
        let severity = match problem.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        // Build diagnostics carry a zero-based line; the CLI prints one-based.
        println!(
            "{}:{}: {severity}: {}",
            name,
            problem.line + 1,
            problem.message
        );
    }

    let Some(ref pdf) = report.pdf else {
        return Err("the build did not produce a PDF".to_string());
    };
    if !report.success {
        return Err(format!("{} errors", report.errors()));
    }

    let build_dir = root.join("build");
    std::fs::create_dir_all(&build_dir).map_err(|error| error.to_string())?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("document");
    let output = build_dir.join(format!("{stem}.pdf"));
    std::fs::copy(pdf, &output)
        .map_err(|error| format!("cannot write {}: {error}", output.display()))?;
    if let Some(synctex) = &report.synctex {
        if synctex.is_file() {
            let _ = std::fs::copy(synctex, build_dir.join(format!("{stem}.synctex.gz")));
        }
    }
    println!("{}", output.display());
    Ok(())
}

/// Run `mut init`.
pub fn init(
    path: Option<PathBuf>,
    no_git: bool,
    name: Option<&str>,
    email: Option<&str>,
) -> Result<(), String> {
    let root = path.unwrap_or_else(|| PathBuf::from("."));
    let outcome = scaffold::init(&root, no_git, name, email)?;
    for created in &outcome.created {
        println!("created {}", created.display());
    }
    for skipped in &outcome.skipped {
        println!("kept    {}", skipped.display());
    }
    match outcome.git {
        crate::git::GitState::Ready if outcome.committed => {
            println!("created repository on branch main");
            println!("committed: Initial project");
        }
        crate::git::GitState::Missing => {
            println!("git is not installed; the project is not versioned");
            println!("install git, then run `git init -b main` and commit");
        }
        _ if no_git => {
            println!("skipped Git; run `git init -b main` when you are ready");
        }
        state => {
            println!("git: {}", state.summary());
        }
    }
    Ok(())
}
