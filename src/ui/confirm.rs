// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! A small confirmation card.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, ConfirmAction, ConfirmState};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &ConfirmState) {
    let theme = app.theme;
    let rect = card::centred(area, 64, 9);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Confirm ",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [body_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let base = Style::default().bg(theme.bg);
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            state.subject.clone(),
            Style::default().fg(theme.fg).bg(theme.bg),
        )),
        Line::from(""),
        Line::from(Span::styled(
            state.detail.clone(),
            Style::default().fg(theme.dim).bg(theme.bg),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .style(base),
        body_area,
    );
    let action = match state.action {
        ConfirmAction::Overwrite(_) => "Enter overwrite   Esc cancel",
        ConfirmAction::Delete(_) => "Enter delete   Esc cancel",
        ConfirmAction::Rename { .. } => "Enter rename   Esc cancel",
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            action,
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        footer_area,
    );
}
