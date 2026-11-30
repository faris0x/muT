// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! A scrollable text card for diffs, logs and blame output.

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, TextView};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &TextView) {
    let theme = app.theme;
    let rect = card::centred(area, 96, area.height.saturating_mul(3) / 4);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            format!(" {} ", state.title),
            Style::default().fg(theme.accent),
        )),
        &theme,
    );

    let visible = usize::from(inner.height);
    let max = state.lines.len().saturating_sub(visible);
    let scroll = state.scroll.min(max);
    let width = usize::from(inner.width);
    let mut lines = Vec::with_capacity(visible);

    for line in state.lines.iter().skip(scroll).take(visible) {
        let colour = if state.diff {
            if line.starts_with("+++") || line.starts_with("---") {
                theme.dim
            } else if line.starts_with('+') {
                theme.ok
            } else if line.starts_with('-') {
                theme.err
            } else if line.starts_with("@@") {
                theme.accent
            } else {
                theme.fg
            }
        } else if line.starts_with("commit ") {
            theme.accent
        } else {
            theme.fg
        };
        let text: String = line.chars().take(width).collect();
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(colour).bg(theme.bg),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        inner,
    );
}
