// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The rendered version title.
//!
//! A tiny standalone document is typeset by PhiTeX and rasterized once, then
//! cached. The image sits on the editor's top border, where the text title
//! would be.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use crate::config::paths;
use crate::pdf;
use crate::tex::embedded::PhitexBackend;
use crate::tex::{BuildRequest, TexBackend};

pub struct TitleImage {
    pub png: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

pub fn spawn(tint: (u8, u8, u8)) -> Receiver<Arc<TitleImage>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("mut-title".to_string())
        .spawn(move || {
            if let Some(image) = cached(tint) {
                let _ = tx.send(image);
                return;
            }
            if let Some(image) = build(tint) {
                let _ = tx.send(image);
            }
        })
        .ok();
    rx
}

fn cache_path((red, green, blue): (u8, u8, u8)) -> PathBuf {
    paths::cache_dir().join("title").join(format!(
        "title-{}-{}-{red:02x}{green:02x}{blue:02x}.png",
        env!("CARGO_PKG_VERSION"),
        pdf::TITLE_DPI
    ))
}

fn cached(tint: (u8, u8, u8)) -> Option<Arc<TitleImage>> {
    let bytes = std::fs::read(cache_path(tint)).ok()?;
    let (width, height) = png_size(&bytes)?;
    Some(Arc::new(TitleImage {
        png: Arc::new(bytes),
        width,
        height,
    }))
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

fn build(tint: (u8, u8, u8)) -> Option<Arc<TitleImage>> {
    let dir = paths::cache_dir().join("title");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("title.tex");
    let text = snippet();
    std::fs::write(&path, &text).ok()?;

    let mut backend = PhitexBackend::with_cache(paths::cache_dir().join("phitex"));
    let report = backend.build(&BuildRequest {
        path: path.clone(),
        text,
        files: Vec::new(),
    });
    if !report.success {
        tracing::warn!(
            problems = ?report.problems.iter().map(|p| &p.message).collect::<Vec<_>>(),
            "the title could not be typeset"
        );
        return None;
    }

    let bytes = std::fs::read(report.pdf?).ok()?;
    let page = pdf::render_title(Arc::new(bytes), tint).ok()?;
    let _ = std::fs::write(cache_path(tint), &page.png);

    Some(Arc::new(TitleImage {
        png: Arc::new(page.png),
        width: page.width,
        height: page.height,
    }))
}

fn snippet() -> String {
    format!(
        "\\documentclass[border=2pt]{{standalone}}\n\
         \\usepackage{{amsmath}}\n\
         \\begin{{document}}\n\
         \\Huge $\\mu T\\text{{ version {}}}$\n\
         \\end{{document}}\n",
        env!("CARGO_PKG_VERSION")
    )
}
