// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::fs::OpenOptions;
use std::path::PathBuf;

use color_eyre::Result;
use tracing_subscriber::EnvFilter;

/// Start file logging and return the path in use. A TUI cannot log to stderr,
/// so every diagnostic goes to a file that the Log tab will eventually show.
pub fn init() -> Result<PathBuf> {
    let path = crate::config::paths::log_file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }

    let file = OpenOptions::new().create(true).append(true).open(&path)?;

    let filter = EnvFilter::try_from_env("MUT_LOG").unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(false)
        .with_writer(move || file.try_clone().expect("log file stays open"))
        .init();

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        log = %path.display(),
        "muT starting"
    );

    Ok(path)
}
