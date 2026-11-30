// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Semantic colour roles. Every background is explicit so the frame reads as
//! one surface in every theme.

use ratatui::style::Color;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub accent: Color,
    pub border: Color,
    pub cursor_line_bg: Color,
    pub selection_bg: Color,
    pub ok: Color,
    pub warn: Color,
    pub err: Color,
    pub stale: Color,
}

pub const NAMES: [&str; 4] = ["frost", "ember", "paper", "monochrome"];

pub fn exists(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn by_name(name: &str) -> Theme {
    match name {
        "ember" => ember(),
        "paper" => paper(),
        "monochrome" => monochrome(),
        _ => frost(),
    }
}

/// The accent role as bytes, for the typeset logo.
pub fn accent_rgb(theme: &Theme) -> [u8; 3] {
    match theme.accent {
        Color::Rgb(red, green, blue) => [red, green, blue],
        _ => [255, 255, 255],
    }
}

/// Cold blue-grey, the default.
pub fn frost() -> Theme {
    Theme {
        bg: Color::Rgb(15, 18, 24),
        fg: Color::Rgb(206, 214, 224),
        dim: Color::Rgb(118, 131, 146),
        accent: Color::Rgb(126, 184, 230),
        border: Color::Rgb(52, 64, 78),
        cursor_line_bg: Color::Rgb(25, 30, 38),
        selection_bg: Color::Rgb(46, 60, 82),
        ok: Color::Rgb(126, 196, 148),
        warn: Color::Rgb(226, 186, 110),
        err: Color::Rgb(232, 118, 118),
        stale: Color::Rgb(168, 152, 200),
    }
}

/// Warm, low light.
pub fn ember() -> Theme {
    Theme {
        bg: Color::Rgb(23, 18, 16),
        fg: Color::Rgb(228, 214, 206),
        dim: Color::Rgb(150, 128, 118),
        accent: Color::Rgb(230, 150, 100),
        border: Color::Rgb(72, 52, 44),
        cursor_line_bg: Color::Rgb(34, 25, 22),
        selection_bg: Color::Rgb(84, 54, 44),
        ok: Color::Rgb(150, 200, 140),
        warn: Color::Rgb(240, 190, 110),
        err: Color::Rgb(235, 110, 100),
        stale: Color::Rgb(190, 160, 200),
    }
}

/// Light paper.
pub fn paper() -> Theme {
    Theme {
        bg: Color::Rgb(246, 244, 240),
        fg: Color::Rgb(40, 44, 50),
        dim: Color::Rgb(120, 126, 134),
        accent: Color::Rgb(40, 100, 170),
        border: Color::Rgb(200, 198, 190),
        cursor_line_bg: Color::Rgb(232, 230, 224),
        selection_bg: Color::Rgb(200, 216, 238),
        ok: Color::Rgb(40, 140, 70),
        warn: Color::Rgb(170, 120, 20),
        err: Color::Rgb(180, 50, 50),
        stale: Color::Rgb(120, 90, 160),
    }
}

/// Greyscale, for e-ink terminals and screenshots.
pub fn monochrome() -> Theme {
    Theme {
        bg: Color::Rgb(14, 14, 14),
        fg: Color::Rgb(222, 222, 222),
        dim: Color::Rgb(140, 140, 140),
        accent: Color::Rgb(245, 245, 245),
        border: Color::Rgb(70, 70, 70),
        cursor_line_bg: Color::Rgb(26, 26, 26),
        selection_bg: Color::Rgb(62, 62, 62),
        ok: Color::Rgb(190, 190, 190),
        warn: Color::Rgb(165, 165, 165),
        err: Color::Rgb(248, 248, 248),
        stale: Color::Rgb(128, 128, 128),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_theme_exists() {
        for name in NAMES {
            assert!(exists(name));
            let theme = by_name(name);
            assert_ne!(theme.bg, theme.fg);
        }
    }

    #[test]
    fn unknown_names_fall_back_to_frost() {
        let fallback = by_name("nope");
        assert_eq!(fallback.bg, frost().bg);
    }
}
