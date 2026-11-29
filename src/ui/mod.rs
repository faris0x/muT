// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Rendering: regions, theme and the phase 0 shell.

pub mod status;
pub mod theme;

use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;

pub fn render(app: &App, frame: &mut Frame) {
    let theme = theme::frost();
    let area = frame.area();

    let [editor_area, status_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

    render_editor(app, frame, editor_area, &theme);
    status::render(app, frame, status_area, &theme);
}

fn render_editor(app: &App, frame: &mut Frame, area: ratatui::layout::Rect, theme: &theme::Theme) {
    let title = format!(" μT {} ", env!("CARGO_PKG_VERSION"));
    let block = Block::bordered()
        .title(Span::styled(title, Style::default().fg(theme.accent)))
        .border_style(Style::default().fg(theme.border));

    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  A terminal LaTeX studio.",
            Style::default().fg(theme.fg),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  Phase 0: foundation. The document core, inspector and engine follow.",
            Style::default().fg(theme.dim),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  workspace  ", Style::default().fg(theme.dim)),
            Span::styled(app.target_label(), Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  log        ", Style::default().fg(theme.dim)),
            Span::styled(
                app.log_path.display().to_string(),
                Style::default().fg(theme.fg),
            ),
        ]),
        Line::from(vec![
            Span::styled("  terminal   ", Style::default().fg(theme.dim)),
            Span::styled(
                format!("{} x {}", area.width, area.height),
                Style::default().fg(theme.fg),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  Ctrl+Q to quit.",
            Style::default().fg(theme.dim),
        )),
    ];

    let body = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(body, area);
}
