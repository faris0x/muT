// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The About logo, typeset by the embedded engine and cropped to its ink.
//! Cached for the process, and only requested when the settings card opens.

use std::sync::{Arc, OnceLock};

use crate::tex::{BuildRequest, TexBackend};

const SOURCE: &str = r"\documentclass{article}
\usepackage[paperwidth=70mm,paperheight=34mm,margin=2mm]{geometry}
\pagestyle{empty}
\begin{document}
\centering
\fontsize{60}{64}\selectfont $\mu T$
\end{document}
";

pub struct Logo {
    pub rgba: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

pub fn cached() -> Option<Arc<Logo>> {
    static CACHE: OnceLock<Option<Arc<Logo>>> = OnceLock::new();
    CACHE.get_or_init(|| render().map(Arc::new)).clone()
}

fn render() -> Option<Logo> {
    let cache = crate::config::paths::cache_dir();
    let sources = cache.join("logo");
    std::fs::create_dir_all(&sources).ok()?;
    let path = sources.join("logo.tex");
    std::fs::write(&path, SOURCE).ok()?;

    // Share the engine's store and formats with the document build.
    let mut backend = crate::tex::embedded::PhitexBackend::with_cache(cache.join("phitex"));
    let report = backend.build(&BuildRequest {
        path,
        text: SOURCE.to_string(),
        files: Vec::new(),
        shell_escape: false,
    });
    if !report.success {
        tracing::warn!("logo typesetting failed");
        return None;
    }
    let pdf = std::fs::read(report.pdf?).ok()?;
    let rendered = crate::pdf::render_page_at_width(Arc::new(pdf), 0, 640, false).ok()?;
    let page = image::load_from_memory(&rendered.png).ok()?.to_rgba8();
    let (width, height) = page.dimensions();
    if width == 0 || height == 0 {
        return None;
    }

    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    for (x, y, pixel) in page.enumerate_pixels() {
        let [red, green, blue, alpha] = pixel.0;
        if alpha > 0 && (red < 245 || green < 245 || blue < 245) {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if min_x > max_x || min_y > max_y {
        return None;
    }

    let margin = 2;
    let left = min_x.saturating_sub(margin);
    let top = min_y.saturating_sub(margin);
    let right = (max_x + margin).min(width - 1);
    let bottom = (max_y + margin).min(height - 1);
    let cropped =
        image::imageops::crop_imm(&page, left, top, right - left + 1, bottom - top + 1).to_image();
    let (width, height) = cropped.dimensions();
    Some(Logo {
        rgba: Arc::new(cropped.into_raw()),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "typesets the logo with the embedded engine"]
    fn the_logo_typesets_and_crops() {
        let logo = cached().expect("logo");
        assert!(logo.width > 80);
        assert!(logo.height > 40);
        assert_eq!(
            u32::try_from(logo.rgba.len()).unwrap(),
            logo.width * logo.height * 4
        );
    }
}
