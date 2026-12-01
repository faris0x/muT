// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Typesetting: build reports, diagnostics and the log.
//!
//! PhiTeX runs in process. TeX's files come from Shelf by default, so no TeX
//! installation is needed; the machine's TeX Live is available as a fallback
//! through kpathsea.

pub mod embedded;
pub mod index;
pub mod knowledge;
pub mod shelf_source;
pub mod synctex;

use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Zero based line in the file.
    pub line: usize,
    pub severity: Severity,
    pub message: String,
    /// The file the problem belongs to. `None` means the build root.
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct BuildReport {
    pub success: bool,
    pub pdf: Option<PathBuf>,
    pub synctex: Option<PathBuf>,
    pub problems: Vec<Problem>,
    pub log: Vec<String>,
    pub elapsed: Duration,
}

impl BuildReport {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            success: false,
            pdf: None,
            synctex: None,
            problems: vec![Problem {
                line: 0,
                severity: Severity::Error,
                message: message.into(),
                path: None,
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

/// Where the engine finds TeX's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TexSource {
    /// TeX Live's files in packs, fetched once and kept. No TeX install.
    #[default]
    Shelf,
    /// The machine's TeX Live, through kpathsea.
    TexLive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TexEngine {
    #[default]
    PdfLatex,
    XeLatex,
}

impl TexEngine {
    pub fn name(self) -> &'static str {
        match self {
            Self::PdfLatex => "pdflatex",
            Self::XeLatex => "xelatex",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "pdflatex" | "pdftex" => Some(Self::PdfLatex),
            "xelatex" | "xetex" => Some(Self::XeLatex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub path: PathBuf,
    pub text: String,
    /// Open buffers other than the root, by path. They are the editor's
    /// text, which may be newer than the file on disk.
    pub files: Vec<(PathBuf, String)>,
    /// Allow `\write18` to run commands. Projects opt in through
    /// `[build] shell_escape`; minted needs it.
    pub shell_escape: bool,
    /// The typesetting engine declared by the project.
    pub engine: TexEngine,
}

/// The engine. One backend lives for the process, so the session keeps its
/// incremental state between builds.
pub trait TexBackend: Send {
    fn build(&mut self, request: &BuildRequest) -> BuildReport;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_severities() {
        let report = BuildReport {
            success: false,
            pdf: None,
            synctex: None,
            problems: vec![
                Problem {
                    line: 0,
                    severity: Severity::Error,
                    message: "e".into(),
                    path: None,
                },
                Problem {
                    line: 1,
                    severity: Severity::Warning,
                    message: "w".into(),
                    path: None,
                },
            ],
            log: Vec::new(),
            elapsed: Duration::ZERO,
        };
        assert_eq!(report.errors(), 1);
        assert_eq!(report.warnings(), 1);
    }
}
