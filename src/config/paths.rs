// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

/// XDG base directory with a home-relative fallback.
fn base(env: &str, fallback: &str) -> PathBuf {
    if let Some(dir) = std::env::var_os(env) {
        return PathBuf::from(dir);
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(fallback),
        None => PathBuf::from("."),
    }
}

pub fn config_dir() -> PathBuf {
    base("XDG_CONFIG_HOME", ".config").join("muT")
}

pub fn state_dir() -> PathBuf {
    base("XDG_STATE_HOME", ".local/state").join("muT")
}

pub fn cache_dir() -> PathBuf {
    base("XDG_CACHE_HOME", ".cache").join("muT")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn log_file() -> PathBuf {
    cache_dir().join("muT.log")
}

pub fn session_dir() -> PathBuf {
    state_dir().join("workspaces")
}

pub fn shelf_dir() -> PathBuf {
    cache_dir().join("shelf")
}
