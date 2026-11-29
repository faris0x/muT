// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! PDF rasterization with hayro, and PNG encoding for the terminal.

use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};

pub const TITLE_DPI: u32 = 1200;

#[derive(Debug, Clone)]
pub struct RenderedPage {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Page size in PDF points, for mapping SyncTeX coordinates.
    pub page_width: f32,
    pub page_height: f32,
    pub pages: usize,
}

/// Render one page at `dpi` and encode it as PNG. A `night` image is
/// inverted, so a white page does not glare in a dark terminal.
pub fn render_page(
    pdf: Arc<Vec<u8>>,
    page: usize,
    dpi: u32,
    night: bool,
) -> Result<RenderedPage, String> {
    render_scaled(pdf, page, None, Some(dpi), night)
}

/// Render one page at a target pixel width. This is the size the terminal can
/// actually show, so it is small enough to upload on every page turn.
pub fn render_page_at_width(
    pdf: Arc<Vec<u8>>,
    page: usize,
    width: u32,
    night: bool,
) -> Result<RenderedPage, String> {
    render_scaled(pdf, page, Some(width), None, night)
}

#[allow(clippy::cast_precision_loss)]
fn render_scaled(
    pdf: Arc<Vec<u8>>,
    page: usize,
    width: Option<u32>,
    dpi: Option<u32>,
    night: bool,
) -> Result<RenderedPage, String> {
    let document = Pdf::new(pdf).map_err(|_| "the PDF could not be read".to_string())?;
    let pages = document.pages();
    let count = pages.len();
    if count == 0 {
        return Err("the PDF has no pages".to_string());
    }
    let index = page.min(count.saturating_sub(1));
    let page = &pages[index];
    let (page_width, page_height) = page.render_dimensions();

    let scale = match width {
        Some(width) => width.max(1) as f32 / page.render_dimensions().0.max(1.0),
        None => dpi.unwrap_or(600) as f32 / 72.0,
    };
    let pixmap = render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );

    let width = u32::from(pixmap.width());
    let height = u32::from(pixmap.height());
    let mut rgba = pixmap.data_as_u8_slice().to_vec();
    if night {
        for pixel in rgba.chunks_exact_mut(4) {
            pixel[0] = 255 - pixel[0];
            pixel[1] = 255 - pixel[1];
            pixel[2] = 255 - pixel[2];
        }
    }

    let png = encode_png(width, height, &rgba)?;
    Ok(RenderedPage {
        png,
        width,
        height,
        page_width,
        page_height,
        pages: count,
    })
}

/// A tiny solid RGBA PNG, used for the cursor highlight overlay.
pub fn solid_png(rgba: [u8; 4]) -> Vec<u8> {
    let size = 4u32;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for _ in 0..size * size {
        pixels.extend_from_slice(&rgba);
    }
    encode_png(size, size, &pixels).unwrap_or_default()
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("PNG header: {error}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|error| format!("PNG data: {error}"))?;
    }
    Ok(out)
}

/// A transparent page tinted for the frame's version title.
#[allow(clippy::cast_precision_loss)]
pub fn render_title(pdf: Arc<Vec<u8>>, tint: (u8, u8, u8)) -> Result<RenderedPage, String> {
    use hayro::vello_cpu::color::palette::css::TRANSPARENT;

    let document = Pdf::new(pdf).map_err(|_| "the PDF could not be read".to_string())?;
    let pages = document.pages();
    if pages.is_empty() {
        return Err("the PDF has no pages".to_string());
    }
    let page = &pages[0];
    let scale = TITLE_DPI as f32 / 72.0;
    let pixmap = render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: TRANSPARENT,
        },
    );

    let width = u32::from(pixmap.width());
    let height = u32::from(pixmap.height());
    let mut rgba = pixmap.data_as_u8_slice().to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        if pixel[3] > 0 {
            pixel[0] = tint.0;
            pixel[1] = tint.1;
            pixel[2] = tint.2;
        }
    }

    let png = encode_png(width, height, &rgba)?;
    Ok(RenderedPage {
        png,
        width,
        height,
        page_width: page.render_dimensions().0,
        page_height: page.render_dimensions().1,
        pages: pages.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a PDF built by the engine"]
    fn renders_a_page() {
        let path = crate::config::paths::cache_dir().join("phitex-shelf-test/out/paper/paper.pdf");
        let bytes = std::fs::read(&path).expect("build the paper first");
        let page = render_page(Arc::new(bytes), 0, 96, false).expect("render");
        assert!(page.png.starts_with(b"\x89PNG"));
        assert!(page.width > 100);
        assert!(page.height > 100);
        assert!(page.pages >= 1);
    }
}
