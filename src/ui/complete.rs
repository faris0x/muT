// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The completion popup and the inline ghost text.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

use crate::app::App;
use crate::ui::theme::Theme;

const MAX_ROWS: usize = 10;
const MAX_WIDTH: u16 = 70;

#[allow(clippy::too_many_lines)]
pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    if app.focus != crate::app::Focus::Editor
        || app.prompt().is_some()
        || app.overlay().is_some()
        || app.image.is_some()
    {
        return;
    }
    let Some(state) = app.completion.as_ref() else {
        return;
    };
    if state.items.is_empty() {
        return;
    }
    let Some((row, _col)) = cursor_screen(app, area) else {
        return;
    };
    let visible = state.items.len().min(MAX_ROWS);
    let height = u16::try_from(visible + 2).unwrap_or(u16::MAX);
    let width = area.width.clamp(24, MAX_WIDTH);
    if area.width < 24 || area.height < 4 {
        return;
    }
    let left = cursor_screen(app, area).map_or(area.x, |(_, col)| {
        col.min(area.right().saturating_sub(width)).max(area.x)
    });
    let below = row.saturating_add(2);
    let top = if below + height <= area.bottom() {
        below
    } else {
        row.saturating_sub(height + 1).max(area.y)
    };
    let popup = Rect::new(left, top, width, height);

    frame.render_widget(Clear, popup);
    let title = match &state.context {
        crate::doc::complete::Context::Command { .. } => " commands ",
        crate::doc::complete::Context::Environment { .. } => " environments ",
        crate::doc::complete::Context::Package { .. } => " packages ",
        crate::doc::complete::Context::Label { .. } => " labels ",
        crate::doc::complete::Context::Citation { .. } => " citations ",
        crate::doc::complete::Context::File { graphics, .. } => {
            if *graphics {
                " images "
            } else {
                " files "
            }
        }
        crate::doc::complete::Context::BibStyle { .. } => " styles ",
    };
    let block = Block::bordered()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.bg));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let width = usize::from(inner.width);
    let start = state
        .selected
        .saturating_sub(MAX_ROWS.saturating_sub(1))
        .min(state.items.len().saturating_sub(visible));
    let mut lines = Vec::with_capacity(visible);
    for (offset, item) in state.items.iter().skip(start).take(visible).enumerate() {
        let selected = start + offset == state.selected;
        let style = if selected {
            Style::default()
                .bg(theme.selection_bg)
                .fg(theme.fg)
                .add_modifier(Modifier::BOLD)
        } else if item.rich {
            Style::default().fg(theme.accent)
        } else {
            Style::default().fg(theme.fg)
        };
        let marker = if selected { "▸ " } else { "  " };
        let mut label = format!("{marker}{}", item.label);
        let detail = &item.detail;
        let label_width = label.chars().count();
        let detail_width = detail.chars().count();
        let pad = width.saturating_sub(label_width + detail_width).max(1);
        if label_width + detail_width + pad > width {
            let keep = width.saturating_sub(detail_width + 3);
            label = label.chars().take(keep).collect();
        }
        let mut spans = vec![Span::styled(label, style)];
        if !detail.is_empty() && detail_width + 2 < width {
            spans.push(Span::styled(" ", style));
            spans.push(Span::styled(
                detail.clone(),
                if selected {
                    style
                } else {
                    Style::default().fg(theme.dim)
                },
            ));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        inner,
    );
}

/// Dim text after the cursor showing the rest of the selected item.
pub fn render_ghost(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    if app.focus != crate::app::Focus::Editor
        || app.prompt().is_some()
        || app.overlay().is_some()
        || app.image.is_some()
    {
        return;
    }
    let Some(ghost) = app.ghost_text() else {
        return;
    };
    let Some((row, col)) = cursor_screen(app, area) else {
        return;
    };
    let line = app.buffer.line_str(app.cursor.line);
    if line.chars().count() > app.cursor.col {
        return;
    }
    let available = usize::from(area.right().saturating_sub(col));
    if available == 0 {
        return;
    }
    let text: String = ghost.chars().take(available).collect();
    if text.is_empty() {
        return;
    }
    let style = Style::default()
        .fg(theme.dim)
        .bg(theme.bg)
        .add_modifier(Modifier::ITALIC);
    frame.buffer_mut().set_string(col, row, text, style);
}

/// The cursor's screen cell inside the editor's inner area.
fn cursor_screen(app: &App, area: Rect) -> Option<(u16, u16)> {
    let (row, col) = app.cursor_row_col();
    if row < app.scroll {
        return None;
    }
    let row = row - app.scroll;
    if row >= usize::from(area.height) {
        return None;
    }
    let col = col
        .saturating_add(usize::from(app.gutter_width()))
        .min(usize::from(area.width.saturating_sub(1)));
    Some((
        area.y + u16::try_from(row).unwrap_or(u16::MAX),
        area.x + u16::try_from(col).unwrap_or(u16::MAX),
    ))
}
