// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The About logo: a rounded square border and `μT`, typeset by the embedded
//! engine in the theme accent on black. The black page becomes the alpha
//! channel, so the logo has no background and sits on the card.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::tex::{BuildRequest, TexBackend};

const SOURCE: &str = r"\documentclass{article}
\usepackage[paperwidth=4cm,paperheight=4cm,margin=0pt]{geometry}
\usepackage{tikz}
\usepackage{graphicx}
\usepackage{xcolor}
\definecolor{accent}{RGB}{__R__,__G__,__B__}
\pagecolor{black}
\pagestyle{empty}
\setlength{\parindent}{0pt}
\begin{document}
\begin{tikzpicture}[x=1cm,y=1cm]
\draw[accent, line width=2.4pt, rounded corners=12pt] (0.2438,0.2438) rectangle (3.7562,3.7562);
\node[accent] at (2,2) {\resizebox{2.8cm}{!}{$\mu T$}};
\end{tikzpicture}
\end{document}
";

pub struct Logo {
    pub accent: [u8; 3],
    pub rgba: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

pub fn cached(accent: [u8; 3]) -> Option<Arc<Logo>> {
    static CACHE: OnceLock<Mutex<HashMap<[u8; 3], Arc<Logo>>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(logo) = cache.get(&accent).cloned() {
        return Some(logo);
    }
    // Hold the lock while typesetting, so two callers never build the same
    // accent twice.
    let logo = Arc::new(render(accent)?);
    cache.insert(accent, logo.clone());
    Some(logo)
}

/// Typeset the logo for every theme except `exclude`. Run on the background
/// thread after the current theme's logo is sent, so switching themes is
/// instant.
pub fn preload(exclude: [u8; 3]) {
    for name in crate::ui::theme::NAMES {
        let accent = crate::ui::theme::accent_rgb(&crate::ui::theme::by_name(name));
        if accent == exclude {
            continue;
        }
        let _ = cached(accent);
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn render(accent: [u8; 3]) -> Option<Logo> {
    let cache = crate::config::paths::cache_dir();
    let sources = cache.join("logo");
    std::fs::create_dir_all(&sources).ok()?;
    let path = sources.join("logo.tex");
    let source = SOURCE
        .replace("__R__", &accent[0].to_string())
        .replace("__G__", &accent[1].to_string())
        .replace("__B__", &accent[2].to_string());
    std::fs::write(&path, &source).ok()?;

    // Share the engine's store and formats with the document build.
    let mut backend = crate::tex::embedded::PhitexBackend::with_cache(cache.join("phitex"));
    let report = backend.build(&BuildRequest {
        path,
        text: source,
        files: Vec::new(),
        shell_escape: false,
        engine: crate::tex::TexEngine::PdfLatex,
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

    // Every channel of the page is the accent colour multiplied by alpha,
    // because the page is black. Recover alpha and paint the accent back.
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    for (x, y, pixel) in page.enumerate_pixels() {
        let [red, green, blue, _] = pixel.0;
        let mut alpha = 0.0_f32;
        for (value, colour) in [(red, accent[0]), (green, accent[1]), (blue, accent[2])] {
            if colour > 0 {
                alpha = alpha.max(f32::from(value) / f32::from(colour));
            }
        }
        let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if alpha > 2 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        pixels.extend_from_slice(&[accent[0], accent[1], accent[2], alpha]);
    }
    if min_x > max_x || min_y > max_y {
        return None;
    }

    let margin = 2;
    let left = min_x.saturating_sub(margin);
    let top = min_y.saturating_sub(margin);
    let right = (max_x + margin).min(width - 1);
    let bottom = (max_y + margin).min(height - 1);
    // One transparent pixel all round, so the border never touches the edge.
    let pad = 1;
    let crop_width = right - left + 1 + pad * 2;
    let crop_height = bottom - top + 1 + pad * 2;
    let mut cropped = vec![0u8; (crop_width * crop_height * 4) as usize];
    for y in top..=bottom {
        for x in left..=right {
            let source = ((y * width + x) * 4) as usize;
            let target = (((y - top + pad) * crop_width + (x - left + pad)) * 4) as usize;
            cropped[target..target + 4].copy_from_slice(&pixels[source..source + 4]);
        }
    }
    Some(Logo {
        accent,
        rgba: Arc::new(cropped),
        width: crop_width,
        height: crop_height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "typesets the logo with the embedded engine"]
    fn the_logo_typesets_with_transparency() {
        let accent = [126, 184, 230];
        let logo = cached(accent).expect("logo");
        assert!(logo.width > 80);
        assert!(logo.height > 80);
        assert!((i64::from(logo.width) - i64::from(logo.height)).abs() < 20);
        assert_eq!(
            u32::try_from(logo.rgba.len()).unwrap(),
            logo.width * logo.height * 4
        );
        assert!(logo.rgba.chunks(4).any(|pixel| pixel[3] == 0));
        let solid = logo
            .rgba
            .chunks(4)
            .find(|pixel| pixel[3] == 255)
            .expect("an opaque pixel");
        assert_eq!(&solid[..3], &accent);
    }
}
