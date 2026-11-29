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

/// The directory name is `mut`; move a directory from the old `muT` name on
/// first run so caches survive the rename. A partial new directory is merged
/// entry by entry, so a cache created before the rename is not lost.
fn renamed(env: &str, fallback: &str, name: &str, old: &str) -> PathBuf {
    let base = base(env, fallback);
    let path = base.join(name);
    let previous = base.join(old);
    if previous.exists() {
        if !path.exists() {
            let _ = std::fs::rename(&previous, &path);
        } else if let Ok(entries) = std::fs::read_dir(&previous) {
            for entry in entries.flatten() {
                let target = path.join(entry.file_name());
                if !target.exists() {
                    let _ = std::fs::rename(entry.path(), target);
                }
            }
            let _ = std::fs::remove_dir(&previous);
        }
    }
    path
}

pub fn config_dir() -> PathBuf {
    renamed("XDG_CONFIG_HOME", ".config", "mut", "muT")
}

pub fn state_dir() -> PathBuf {
    renamed("XDG_STATE_HOME", ".local/state", "mut", "muT")
}

pub fn cache_dir() -> PathBuf {
    renamed("XDG_CACHE_HOME", ".cache", "mut", "muT")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn log_file() -> PathBuf {
    cache_dir().join("mut.log")
}

pub fn session_dir() -> PathBuf {
    state_dir().join("workspaces")
}

pub fn shelf_dir() -> PathBuf {
    cache_dir().join("shelf")
}
