// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Typesetting: build reports, diagnostics and the log.
//!
//! The backend trait is the seam between the editor and the engine. The
//! embedded PhiTeX backend uses the buffer text directly; the pdflatex bridge
//! is kept for builds without the `phitex` feature until the embedded path is
//! the default.

#[cfg(feature = "phitex")]
pub mod embedded;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Zero based line in the main file.
    pub line: usize,
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct BuildReport {
    pub success: bool,
    pub pdf: Option<PathBuf>,
    pub problems: Vec<Problem>,
    pub log: Vec<String>,
    pub elapsed: Duration,
}

impl BuildReport {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            success: false,
            pdf: None,
            problems: vec![Problem {
                line: 0,
                severity: Severity::Error,
                message: message.into(),
            }],
            log: Vec::new(),
            elapsed: Duration::ZERO,
        }
    }

    pub fn errors(&self) -> usize {
        self.problems
            .iter()
            .filter(|problem| problem.severity == Severity::Error)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.problems
            .iter()
            .filter(|problem| problem.severity == Severity::Warning)
            .count()
    }
}

#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub path: PathBuf,
    pub text: String,
}

/// The seam for the engine. One backend lives for the process, so an embedded
/// session can keep its incremental state between builds.
pub trait TexBackend: Send {
    fn build(&mut self, request: &BuildRequest) -> BuildReport;
}

/// A bridge backend for builds without the `phitex` feature.
pub struct PdflatexBackend;

impl TexBackend for PdflatexBackend {
    fn build(&mut self, request: &BuildRequest) -> BuildReport {
        build_with_pdflatex(&request.path)
    }
}

fn build_with_pdflatex(root: &Path) -> BuildReport {
    let start = Instant::now();
    let Some(parent) = root.parent() else {
        return BuildReport::error("the document has no directory");
    };
    let Some(name) = root.file_name().and_then(|name| name.to_str()) else {
        return BuildReport::error("the document has no file name");
    };
    let stem = root
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("document");

    let out_dir = crate::config::paths::cache_dir()
        .join("build")
        .join(format!("{stem}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    if let Err(error) = fs::create_dir_all(&out_dir) {
        return BuildReport::error(format!("cannot create the build directory: {error}"));
    }

    let output = Command::new("pdflatex")
        .current_dir(parent)
        .args([
            "-interaction=nonstopmode",
            "-file-line-error",
            "-output-directory",
        ])
        .arg(&out_dir)
        .arg(name)
        .output();

    let output = match output {
        Ok(output) => output,
        Err(error) => {
            return BuildReport {
                elapsed: start.elapsed(),
                ..BuildReport::error(format!("pdflatex could not start: {error}"))
            };
        }
    };

    let log_path = out_dir.join(format!("{stem}.log"));
    let log_text = fs::read_to_string(&log_path)
        .unwrap_or_else(|_| String::from_utf8_lossy(&output.stdout).into_owned());
    let problems = parse_log(&log_text);
    let pdf = out_dir.join(format!("{stem}.pdf"));
    let success = output.status.success() && pdf.is_file();

    let mut log: Vec<String> = log_text
        .lines()
        .rev()
        .take(2000)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(str::to_string)
        .collect();
    if log.is_empty() {
        log.push(format!("pdflatex exited with {}", output.status));
    }

    BuildReport {
        success,
        pdf: pdf.is_file().then_some(pdf),
        problems,
        log,
        elapsed: start.elapsed(),
    }
}

/// Pull errors and warnings out of a pdfLaTeX log.
pub fn parse_log(log: &str) -> Vec<Problem> {
    let lines: Vec<&str> = log.lines().collect();
    let mut problems = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];

        if let Some((number, message)) = file_line_error(line) {
            problems.push(Problem {
                line: number,
                severity: Severity::Error,
                message: message.to_string(),
            });
        } else if let Some(message) = line.strip_prefix('!') {
            let mut at = 0;
            for follow in lines.iter().skip(index + 1).take(8) {
                if let Some(rest) = follow.strip_prefix("l.") {
                    if let Some(number) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|number| number.parse::<usize>().ok())
                    {
                        at = number.saturating_sub(1);
                    }
                    break;
                }
            }
            problems.push(Problem {
                line: at,
                severity: Severity::Error,
                message: message.trim().to_string(),
            });
        } else if line.starts_with("LaTeX Warning:")
            || (line.starts_with("Package") && line.contains("Warning:"))
        {
            problems.push(Problem {
                line: warning_line(line),
                severity: Severity::Warning,
                message: line.trim().to_string(),
            });
        }

        index += 1;
    }

    problems.dedup_by(|a, b| a.line == b.line && a.message == b.message);
    problems
}

fn file_line_error(line: &str) -> Option<(usize, &str)> {
    let (_, rest) = line.split_once(".tex:")?;
    let (number, message) = rest.split_once(':')?;
    let number = number.parse::<usize>().ok()?;
    Some((number.saturating_sub(1), message.trim()))
}

fn warning_line(line: &str) -> usize {
    line.split("on input line ")
        .nth(1)
        .and_then(|rest| {
            rest.split(|ch: char| !ch.is_ascii_digit())
                .next()
                .and_then(|number| number.parse::<usize>().ok())
        })
        .map_or(0, |number| number.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_line_errors() {
        let log = "./paper.tex:12: Undefined control sequence.\n";
        let problems = parse_log(log);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].line, 11);
        assert_eq!(problems[0].severity, Severity::Error);
        assert!(problems[0].message.contains("Undefined"));
    }

    #[test]
    fn reads_bang_errors_with_the_following_line() {
        let log = "! Missing $ inserted.\n<inserted text>\n                \nl.42 x^2\n";
        let problems = parse_log(log);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].line, 41);
    }

    #[test]
    fn reads_warnings_with_their_line() {
        let log = "LaTeX Warning: Reference `fig:x' on page 1 undefined on input line 27.\n";
        let problems = parse_log(log);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warning);
        assert_eq!(problems[0].line, 26);
    }

    #[test]
    fn counts_severities() {
        let report = BuildReport {
            success: false,
            pdf: None,
            problems: vec![
                Problem {
                    line: 0,
                    severity: Severity::Error,
                    message: "e".into(),
                },
                Problem {
                    line: 1,
                    severity: Severity::Warning,
                    message: "w".into(),
                },
            ],
            log: Vec::new(),
            elapsed: Duration::ZERO,
        };
        assert_eq!(report.errors(), 1);
        assert_eq!(report.warnings(), 1);
    }
}
