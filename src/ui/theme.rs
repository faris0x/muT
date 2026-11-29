// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Semantic colour roles. Backgrounds stay unset so the terminal theme shows
//! through everywhere except selection and floating card backdrops.

use ratatui::style::Color;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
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

/// Cold blue-grey, the default.
pub fn frost() -> Theme {
    Theme {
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
