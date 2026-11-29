// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

#![cfg(feature = "phitex")]

use std::path::PathBuf;

use mu_t::tex::embedded::PhitexBackend;
use mu_t::tex::{BuildRequest, TexBackend};

#[test]
fn embedded_builds_and_rebuilds_incrementally() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
    let text = std::fs::read_to_string(&path).expect("the fixture");
    let cache = mu_t::config::paths::cache_dir().join("phitex-test");

    let mut backend = PhitexBackend::with_cache(cache);

    let first = backend.build(&BuildRequest {
        path: path.clone(),
        text: text.clone(),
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
    let second = backend.build(&BuildRequest { path, text: edited });
    eprintln!(
        "second: success={} elapsed={:?}",
        second.success, second.elapsed
    );
    assert!(second.success, "the incremental build failed");

    let after = std::fs::read(second.pdf.expect("a PDF")).expect("the PDF");
    assert_ne!(before, after, "the edit did not reach the PDF");
}
