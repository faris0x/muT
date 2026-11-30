// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The commit card: the message field and the files that will be included.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, CommitState};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &CommitState) {
    let theme = app.theme;
    let rect = card::centred(area, 88, area.height.saturating_mul(3) / 5);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Commit ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [list_area, input_area, hint_area] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    let width = usize::from(list_area.width);
    let mut lines = Vec::new();
    for file in state.files.iter().take(usize::from(list_area.height)) {
        let relative = file.path.strip_prefix(&state.repo).unwrap_or(&file.path);
        let text = format!(" {}{} {}", file.index, file.worktree, relative.display());
        let text: String = text.chars().take(width).collect();
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(theme.fg).bg(theme.bg),
        )));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            " Nothing to commit",
            Style::default().fg(theme.dim).bg(theme.bg),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        list_area,
    );

    let text = format!(" Message: {}", state.message);
    let cursor = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            text,
            Style::default().fg(theme.fg).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        input_area,
    );
    frame.set_cursor_position((
        (input_area.x + cursor).min(input_area.x + input_area.width.saturating_sub(1)),
        input_area.y,
    ));

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Enter commit   Esc cancel   whole working tree",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        hint_area,
    );
}
