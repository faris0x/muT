// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;
use crate::ui::theme::Theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let right = "Ctrl+Q quit ";
    let right_width = u16::try_from(right.chars().count()).unwrap_or(u16::MAX);

    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(right_width)]).areas(area);

    let left = Line::from(vec![
        Span::styled(
            " NORMAL ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {} ", env!("CARGO_PKG_VERSION")),
            Style::default().fg(theme.dim),
        ),
        Span::styled("phase 0", Style::default().fg(theme.dim)),
    ]);

    frame.render_widget(
        Paragraph::new(left).style(Style::default().bg(theme.border)),
        left_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            right,
            Style::default().fg(theme.dim),
        )))
        .style(Style::default().bg(theme.border))
        .right_aligned(),
        right_area,
    );

    // Keep the unused parameter meaningful for later phases.
    let _ = app;
}
