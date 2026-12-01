// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The project layer: manifest, layout rules, the TeX scanner and the check
//! pipeline that `mut check` and the editor both use.

pub mod check;
pub mod layout;
pub mod manifest;
pub mod paths;
pub mod refs;
pub mod scaffold;
pub mod texscan;

use std::path::PathBuf;

pub use crate::tex::Severity;
pub use check::{check, CheckReport, Issue};
pub use manifest::{load as load_manifest, ProjectManifest};

/// A project is a root directory, its manifest and the Git state found there.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: ProjectManifest,
    pub git: crate::git::GitState,
}

impl Project {
    /// Load the project rooted at `root`, or at `root`'s directory when a file
    /// is given. Does not search above the directory.
    pub fn find(root: &std::path::Path) -> Result<Self, String> {
        let root = if root.is_file() {
            root.parent().unwrap_or(std::path::Path::new("."))
        } else {
            root
        };
        let manifest = load_manifest(root).map_err(|error| error.message())?;
        Ok(Self {
            root: root.to_path_buf(),
            manifest,
            git: crate::git::detect(root),
        })
    }

    /// Path to a declared entrypoint, resolved under the root.
    pub fn entrypoint(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn default_entrypoint(&self) -> PathBuf {
        self.root.join(&self.manifest.default)
    }

    pub fn has_entrypoint(&self, path: &std::path::Path) -> bool {
        self.manifest
            .entrypoints
            .iter()
            .any(|name| self.root.join(name) == path)
    }
}
