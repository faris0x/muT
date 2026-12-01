// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use r#mut::tex::embedded::PhitexBackend;
use r#mut::tex::{BuildRequest, TexBackend, TexSource};

#[test]
#[ignore = "needs TeX Live; the Shelf path is the default"]
fn embedded_builds_and_rebuilds_incrementally() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
    let text = std::fs::read_to_string(&path).expect("the fixture");
    let cache = r#mut::config::paths::cache_dir().join("phitex-test");

    let mut backend = PhitexBackend::with_cache_and_source(cache, TexSource::TexLive);

    let first = backend.build(&BuildRequest {
        path: path.clone(),
        text: text.clone(),
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    eprintln!(
        "first: success={} elapsed={:?}",
        first.success, first.elapsed
    );
    for problem in &first.problems {
        eprintln!(
            "{:?} line {}: {}",
            problem.severity,
            problem.line + 1,
            problem.message
        );
    }
    assert!(first.success, "the first embedded build failed");
    let pdf = first.pdf.expect("a PDF");
    let before = std::fs::read(&pdf).expect("the PDF");

    let edited = text.replace(
        "Incremental Typesetting for the Terminal",
        "Incremental Typesetting for the Terminal, Revised",
    );
    let second = backend.build(&BuildRequest {
        path,
        text: edited,
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    eprintln!(
        "second: success={} elapsed={:?}",
        second.success, second.elapsed
    );
    assert!(second.success, "the incremental build failed");

    let after = std::fs::read(second.pdf.expect("a PDF")).expect("the PDF");
    assert_ne!(before, after, "the edit did not reach the PDF");
}

#[test]
#[ignore = "needs network on the first run"]
fn shelf_builds_without_texlive() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
    let text = std::fs::read_to_string(&path).expect("the fixture");
    let cache = r#mut::config::paths::cache_dir().join("phitex-shelf-test");

    let mut backend = PhitexBackend::with_cache_and_source(cache, TexSource::Shelf);
    let report = backend.build(&BuildRequest {
        path: path.clone(),
        text: text.clone(),
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    eprintln!(
        "shelf: success={} elapsed={:?} pdf={:?}",
        report.success, report.elapsed, report.pdf
    );
    for problem in &report.problems {
        eprintln!(
            "{:?} line {}: {}",
            problem.severity,
            problem.line + 1,
            problem.message
        );
    }
    assert!(report.success, "the Shelf build failed");

    let edited = text.replace(
        "Incremental Typesetting for the Terminal",
        "Incremental Typesetting from Shelf",
    );
    let second = backend.build(&BuildRequest {
        path,
        text: edited,
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    eprintln!(
        "shelf edit: success={} elapsed={:?}",
        second.success, second.elapsed
    );
    assert!(second.success, "the Shelf edit failed");
}

#[test]
#[ignore = "needs network on the first run"]
fn shelf_reports_the_error_line() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/broken.tex");
    let text = std::fs::read_to_string(&path).expect("the fixture");
    let cache = r#mut::config::paths::cache_dir().join("phitex-shelf-test");

    let mut backend = PhitexBackend::with_cache_and_source(cache, TexSource::Shelf);
    let report = backend.build(&BuildRequest {
        path,
        text,
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    eprintln!(
        "shelf error: success={} problems={:?}",
        report.success,
        report.problems.len()
    );
    assert!(!report.success);
    let error = report
        .problems
        .iter()
        .find(|problem| problem.severity == r#mut::tex::Severity::Error)
        .expect("an error");
    assert_eq!(error.line, 6, "\\undefinedcommand is on line 7");
}

#[test]
#[ignore = "needs network on the first run"]
fn builds_an_unsaved_included_buffer() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
    let intro = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/paper/sections/01-introduction.tex");
    let text = std::fs::read_to_string(&path).expect("the fixture");
    let intro_text = std::fs::read_to_string(&intro).expect("the section");
    let cache = r#mut::config::paths::cache_dir().join("phitex-shelf-test");
    let mut backend = PhitexBackend::with_cache_and_source(cache, TexSource::Shelf);

    let first = backend.build(&BuildRequest {
        path: path.clone(),
        text: text.clone(),
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    assert!(first.success, "the first build failed");
    let before = std::fs::read(first.pdf.expect("a PDF")).expect("the PDF");

    let edited = intro_text.replace(
        "distance between a keystroke",
        "unsaved distance between a keystroke",
    );
    let second = backend.build(&BuildRequest {
        path,
        text,
        files: vec![(intro, edited)],
        shell_escape: false,
        engine: r#mut::tex::TexEngine::PdfLatex,
    });
    assert!(second.success, "the unsaved edit failed");
    let after = std::fs::read(second.pdf.expect("a PDF")).expect("the PDF");
    assert_ne!(before, after, "the unsaved section did not reach the PDF");
}

#[test]
#[ignore = "needs network on the first run; builds Arabic with Shelf"]
fn xelatex_builds_the_arabic_fixture() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/arabic/arabic.tex");
    let text = std::fs::read_to_string(&path).expect("the fixture");
    let cache = r#mut::config::paths::cache_dir().join("phitex-arabic-test");
    let mut backend = PhitexBackend::with_cache_and_source(cache, TexSource::Shelf);
    let report = backend.build(&BuildRequest {
        path,
        text,
        files: Vec::new(),
        shell_escape: false,
        engine: r#mut::tex::TexEngine::XeLatex,
    });
    assert!(report.success, "Arabic build failed: {:?}", report.problems);
    let pdf = report.pdf.expect("a PDF");
    let bytes = std::fs::read(&pdf).expect("the PDF bytes");
    assert!(bytes.starts_with(b"%PDF"));
    let rendered = r#mut::pdf::render_page_at_width(std::sync::Arc::new(bytes), 0, 400, false)
        .expect("a rendered page");
    assert!(!rendered.png.is_empty());
}
