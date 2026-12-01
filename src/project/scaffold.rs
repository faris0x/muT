// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! `mut init`: write the project skeleton, then make the first commit when Git
//! is available.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use crate::git::{self, GitState};

pub const MANIFEST: &str = r#"schema = 1

[project]
entrypoints = ["main.tex"]
default = "main.tex"

[build]
shell_escape = false
engine = "pdflatex"
"#;

pub const README: &str = r"# Paper

A μT project.

- `mut` opens the editor.
- `mut build` writes `build/main.pdf`.
- `mut check` validates the project layout.

Sections live in `sections/`, figures in `figures/`, data in `data/`,
references in `bib/`.
";

pub const GITIGNORE: &str = r"build/
*.aux
*.log
*.out
*.toc
*.lof
*.lot
*.bbl
*.blg
*.bcf
*.run.xml
*.fdb_latexmk
*.fls
*.synctex.gz
*.nav
*.snm
*.vrb
*~
.DS_Store
Thumbs.db
";

pub const EDITORCONFIG: &str = r"root = true

[*]
charset = utf-8
end_of_line = lf
insert_final_newline = true
indent_style = space
indent_size = 2

[*.tex]
indent_size = 2
";

pub const MAIN_TEX: &str = r"\documentclass{article}

\title{A paper}
\author{}

\begin{document}
\maketitle

\input{sections/01-introduction}

\end{document}
";

pub const INTRODUCTION: &str = r"\section{Introduction}

Start writing here.
";

const FILES: [(&str, &str); 6] = [
    ("mutproject.toml", MANIFEST),
    ("README.md", README),
    (".gitignore", GITIGNORE),
    (".editorconfig", EDITORCONFIG),
    ("main.tex", MAIN_TEX),
    ("sections/01-introduction.tex", INTRODUCTION),
];

#[derive(Debug, Clone)]
pub struct InitOutcome {
    pub root: PathBuf,
    pub created: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub git: GitState,
    pub committed: bool,
}

/// Create the project files that are absent. Never overwrites.
pub fn write_files(root: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let mut created = Vec::new();
    let mut skipped = Vec::new();
    for (relative, content) in FILES {
        let path = root.join(relative);
        if path.exists() {
            skipped.push(path);
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&path, content).map_err(|error| format!("{}: {error}", path.display()))?;
        created.push(path);
    }
    Ok((created, skipped))
}

/// Scaffold, then initialise and commit when Git is available.
pub fn init(
    root: &Path,
    no_git: bool,
    name: Option<&str>,
    email: Option<&str>,
) -> Result<InitOutcome, String> {
    let (created, skipped) = write_files(root)?;
    let mut outcome = InitOutcome {
        root: root.to_path_buf(),
        created,
        skipped,
        git: git::detect(root),
        committed: false,
    };
    if no_git || outcome.git == GitState::Missing {
        return Ok(outcome);
    }

    if !outcome.git.is_ready() {
        git::init(root)?;
        outcome.git = git::detect(root);
    }

    match (name, email) {
        (Some(name), Some(email)) => git::set_identity(root, name, email)?,
        _ => {
            if git::identity(root).is_none() {
                let (name, email) = prompt_identity(name, email)?;
                git::set_identity(root, &name, &email)?;
            }
        }
    }

    git::commit_initial(root)?;
    outcome.committed = true;
    outcome.git = git::detect(root);
    Ok(outcome)
}

fn prompt_identity(name: Option<&str>, email: Option<&str>) -> Result<(String, String), String> {
    if !std::io::stdin().is_terminal() {
        return Err(
            "Git identity is not configured. Pass --name and --email, or configure `git config --global user.name` and `user.email`."
                .to_string(),
        );
    }
    let name = match name {
        Some(name) => name.to_string(),
        None => ask("Git user.name: ")?,
    };
    let email = match email {
        Some(email) => email.to_string(),
        None => ask("Git user.email: ")?,
    };
    if name.trim().is_empty() || email.trim().is_empty() {
        return Err("Git identity cannot be empty".to_string());
    }
    Ok((name, email))
}

fn ask(prompt: &str) -> Result<String, String> {
    use std::io::Write;
    print!("{prompt}");
    std::io::stdout()
        .flush()
        .map_err(|error| error.to_string())?;
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|error| error.to_string())?;
    Ok(line.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("mut-init-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn writes_the_skeleton_and_skips_existing_files() {
        let root = scratch("files");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("README.md"), "mine\n").unwrap();
        let (created, skipped) = write_files(&root).unwrap();
        assert_eq!(created.len(), 5);
        assert_eq!(skipped, vec![root.join("README.md")]);
        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).unwrap(),
            "mine\n"
        );
        assert!(root.join("mutproject.toml").is_file());
        assert!(root.join("sections/01-introduction.tex").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_scaffold_parses_as_a_manifest() {
        assert!(crate::project::manifest::parse(MANIFEST).is_ok());
    }

    #[test]
    fn init_without_git_still_writes_the_project() {
        let root = scratch("no-git");
        let outcome = init(&root, true, None, None).unwrap();
        assert!(!outcome.committed);
        assert!(root.join("main.tex").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn init_commits_when_git_is_available() {
        let available = std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success());
        if !available {
            return;
        }
        let root = scratch("commit");
        let outcome = init(&root, false, Some("Test"), Some("test@example.com")).unwrap();
        assert!(outcome.committed);
        assert_eq!(outcome.git, GitState::Ready);
        let log = std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["log", "-1", "--pretty=%s"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "Initial project"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
