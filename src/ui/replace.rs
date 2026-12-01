// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The interactive replace card.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, ReplaceState};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &ReplaceState) {
    let theme = app.theme;
    let rect = card::centred(area, 70, 9);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Replace ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [body_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let base = Style::default().bg(theme.bg);
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" Find:    ", Style::default().fg(theme.dim).bg(theme.bg)),
            Span::styled(
                state.query.clone(),
                Style::default().fg(theme.fg).bg(theme.bg),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Replace: ", Style::default().fg(theme.dim).bg(theme.bg)),
            Span::styled(
                state.replacement.clone(),
                Style::default().fg(theme.fg).bg(theme.bg),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            format!(" {} replaced", state.replaced),
            Style::default().fg(theme.dim).bg(theme.bg),
        )),
    ];
    if state.next.is_none() {
        lines.push(Line::from(Span::styled(
            " No matches left",
            Style::default().fg(theme.warn).bg(theme.bg),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Left).style(base),
        body_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Enter replace   n skip   a all   Esc done",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        footer_area,
    );
}
