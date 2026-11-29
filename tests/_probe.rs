#![cfg(feature = "phitex")]
use mu_t::tex::embedded::PhitexBackend;
use mu_t::tex::{BuildRequest, TexBackend};

#[test]
fn probe() {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
    let text = std::fs::read_to_string(&path).unwrap();
    let cache = mu_t::config::paths::cache_dir().join("phitex");
    let mut backend = PhitexBackend::with_cache(cache);
    let report = backend.build(&BuildRequest { path, text });
    eprintln!("success={} elapsed={:?}", report.success, report.elapsed);
    for problem in &report.problems {
        eprintln!(
            "{:?} {}: {}",
            problem.severity,
            problem.line + 1,
            problem.message
        );
    }
}
