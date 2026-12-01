// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The unsaved-changes card.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, DirtyAction, DirtyState};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &DirtyState) {
    let theme = app.theme;
    let rect = card::centred(area, 64, 11);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Unsaved changes ",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [body_area, choices_area, footer_area] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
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

    let labels = match state.action {
        DirtyAction::Close => ["Save", "Discard", "Cancel"],
        DirtyAction::Quit => ["Save all", "Discard all", "Cancel"],
    };
    let mut choices = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        if index > 0 {
            choices.push(Span::styled("   ", base));
        }
        let selected = index == state.selected;
        choices.push(Span::styled(
            format!(" {label} "),
            if selected {
                Style::default()
                    .fg(theme.accent)
                    .bg(theme.selection_bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.fg).bg(theme.bg)
            },
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(choices))
            .alignment(Alignment::Center)
            .style(base),
        choices_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " ←/→ choose   Enter confirm   Esc cancel",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        footer_area,
    );
}
