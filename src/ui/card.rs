// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Floating cards: the dimmed backdrop, a centred rect and the card frame.

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Clear};
use ratatui::Frame;

use crate::ui::theme::Theme;

/// A card rect centred in `area`, clamped so it never touches the edge.
pub fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2)).max(10);
    let height = height.min(area.height.saturating_sub(2)).max(5);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

/// Draw the card frame and return its inner rect.
pub fn frame(frame: &mut Frame, area: Rect, title: Line<'static>, theme: &Theme) -> Rect {
    frame_aligned(frame, area, title, theme, Alignment::Left)
}

/// A card whose title sits in the middle of the top border.
pub fn frame_centred(frame: &mut Frame, area: Rect, title: Line<'static>, theme: &Theme) -> Rect {
    frame_aligned(frame, area, title, theme, Alignment::Center)
}

fn frame_aligned(
    frame: &mut Frame,
    area: Rect,
    title: Line<'static>,
    theme: &Theme,
    alignment: Alignment,
) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.bg))
        .title(title)
        .title_alignment(alignment);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Darken everything already drawn. Terminals cannot blend, so each cell is
/// pushed toward black by a fixed percentage.
pub fn dim(frame: &mut Frame, area: Rect) {
    let buffer = frame.buffer_mut();
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buffer[(x, y)];
            cell.fg = dimmed(cell.fg, 55);
            cell.bg = dimmed(cell.bg, 45);
        }
    }
}

fn dimmed(color: Color, percent: u16) -> Color {
    match color {
        Color::Rgb(red, green, blue) => Color::Rgb(
            scale(red, percent),
            scale(green, percent),
            scale(blue, percent),
        ),
        Color::Reset => Color::Rgb(9, 10, 13),
        other => other,
    }
}

fn scale(value: u8, percent: u16) -> u8 {
    let scaled = u16::from(value) * percent / 100;
    u8::try_from(scaled).unwrap_or(value)
}
