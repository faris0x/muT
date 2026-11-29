// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;
use std::process::Command;

use mu_t::tex::{BuildRequest, PdflatexBackend, Severity, TexBackend};

fn pdflatex_available() -> bool {
    Command::new("pdflatex")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/paper")
        .join(name)
}

fn request(name: &str) -> BuildRequest {
    let path = path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    BuildRequest { path, text }
}

#[test]
fn builds_the_paper_when_pdflatex_is_installed() {
    if !pdflatex_available() {
        return;
    }
    let mut backend = PdflatexBackend;
    let report = backend.build(&request("paper.tex"));
    assert!(
        report.success,
        "build failed: {:?}",
        report
            .problems
            .iter()
            .map(|problem| &problem.message)
            .collect::<Vec<_>>()
    );
    let pdf = report.pdf.expect("a PDF");
    assert!(pdf.is_file());
    assert!(!report.log.is_empty());
}

#[test]
fn reports_the_error_line_of_a_broken_document() {
    if !pdflatex_available() {
        return;
    }
    let mut backend = PdflatexBackend;
    let report = backend.build(&request("broken.tex"));
    assert!(!report.success);
    let error = report
        .problems
        .iter()
        .find(|problem| problem.severity == Severity::Error)
        .expect("an error");
    assert_eq!(error.line, 6, "\\undefinedcommand is on line 7");
    assert!(error.message.contains("Undefined control sequence"));
}
