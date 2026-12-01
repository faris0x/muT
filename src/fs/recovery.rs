// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Crash snapshots. A snapshot holds the live text and cursor of a buffer in
//! the cache. Startup can offer it back after an unclean exit.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::paths;
use crate::fs::save::{atomic_write_private, hash_bytes, hash_path};

const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema: u32,
    pub path: Option<PathBuf>,
    pub name: String,
    pub text: String,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub scroll: usize,
    pub anchor_line: Option<usize>,
    pub anchor_col: Option<usize>,
    pub modified: bool,
    pub disk_mtime: Option<u64>,
    pub disk_size: Option<u64>,
    pub saved_at: u64,
    pub hash: u64,
}

impl Snapshot {
    pub fn current(
        path: Option<&Path>,
        name: String,
        text: String,
        cursor: (usize, usize),
        scroll: usize,
        anchor: Option<(usize, usize)>,
        modified: bool,
    ) -> Self {
        let disk = path.and_then(|path| std::fs::metadata(path).ok());
        let disk_mtime = disk.as_ref().and_then(|metadata| {
            metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|time| time.as_secs())
        });
        Self {
            schema: SCHEMA,
            path: path.map(Path::to_path_buf),
            name,
            hash: hash_bytes(text.as_bytes()),
            text,
            cursor_line: cursor.0,
            cursor_col: cursor.1,
            scroll,
            anchor_line: anchor.map(|anchor| anchor.0),
            anchor_col: anchor.map(|anchor| anchor.1),
            modified,
            disk_mtime,
            disk_size: disk.map(|metadata| metadata.len()),
            saved_at: now(),
        }
    }

    pub fn key(&self) -> String {
        match &self.path {
            Some(path) => format!("{:016x}", hash_path(path)),
            None => format!("untitled-{:016x}", hash_bytes(self.name.as_bytes())),
        }
    }
}

pub fn session_dir(root: &Path) -> PathBuf {
    paths::cache_dir()
        .join("recovery")
        .join(format!("{:016x}", hash_path(root)))
}

pub fn write(directory: &Path, snapshot: &Snapshot) -> std::io::Result<()> {
    let path = directory.join(format!("{}.json", snapshot.key()));
    let bytes = serde_json::to_vec(snapshot).map_err(std::io::Error::other)?;
    atomic_write_private(&path, &bytes)
}

pub fn list(directory: &Path) -> Vec<Snapshot> {
    let Ok(read) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut snapshots: Vec<Snapshot> = read
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                return None;
            }
            let bytes = std::fs::read(&path).ok()?;
            let snapshot: Snapshot = serde_json::from_slice(&bytes).ok()?;
            (snapshot.schema == SCHEMA).then_some(snapshot)
        })
        .collect();
    snapshots.sort_by_key(|snapshot| snapshot.saved_at);
    snapshots
}

pub fn remove(directory: &Path, snapshot: &Snapshot) {
    let _ = std::fs::remove_file(directory.join(format!("{}.json", snapshot.key())));
}

pub fn remove_path(directory: &Path, path: &Path) {
    let _ = std::fs::remove_file(directory.join(format!("{:016x}.json", hash_path(path))));
}

pub fn remove_tree(directory: &Path, path: &Path) {
    let Ok(read) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in read.flatten() {
        let file = entry.path();
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let Ok(snapshot) = serde_json::from_slice::<Snapshot>(&bytes) else {
            continue;
        };
        if snapshot
            .path
            .as_deref()
            .is_some_and(|snapshot_path| snapshot_path.starts_with(path))
        {
            let _ = std::fs::remove_file(file);
        }
    }
}

pub fn remove_all(directory: &Path) {
    let _ = std::fs::remove_dir_all(directory);
}

pub fn cleanup(max_age_seconds: u64) {
    let root = paths::cache_dir().join("recovery");
    let Ok(read) = std::fs::read_dir(&root) else {
        return;
    };
    let now = now();
    for entry in read.flatten() {
        let path = entry.path();
        let stale = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|time| now.saturating_sub(time.as_secs()) > max_age_seconds);
        if stale {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Snapshots written most recently, for the panic hook. The hook cannot reach
/// the App, so it flushes this copy.
static LAST: std::sync::Mutex<Vec<(PathBuf, Snapshot)>> = std::sync::Mutex::new(Vec::new());

pub fn remember(items: Vec<(PathBuf, Snapshot)>) {
    if let Ok(mut last) = LAST.lock() {
        *last = items;
    }
}

pub fn flush_remembered() {
    let items = LAST
        .lock()
        .map(|mut last| std::mem::take(&mut *last))
        .unwrap_or_default();
    for (directory, snapshot) in items {
        let _ = write(&directory, &snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mut-recovery-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn snapshots_round_trip() {
        let dir = temp("round");
        let snapshot = Snapshot::current(
            Some(Path::new("/tmp/paper.tex")),
            "paper.tex".into(),
            "hello".into(),
            (2, 3),
            1,
            Some((1, 0)),
            true,
        );
        write(&dir, &snapshot).unwrap();
        let found = list(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "hello");
        assert_eq!(found[0].cursor_line, 2);
        remove(&dir, &snapshot);
        assert!(list(&dir).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remembered_snapshots_flush_on_demand() {
        let dir = temp("remember");
        let snapshot = Snapshot::current(
            None,
            "untitled".into(),
            "text".into(),
            (0, 0),
            0,
            None,
            true,
        );
        remember(vec![(dir.clone(), snapshot.clone())]);
        flush_remembered();
        let found = list(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "text");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn untitled_snapshots_have_a_name_key() {
        let snapshot = Snapshot::current(
            None,
            "untitled".into(),
            String::new(),
            (0, 0),
            0,
            None,
            false,
        );
        assert!(snapshot.key().starts_with("untitled-"));
    }
}
