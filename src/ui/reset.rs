// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Confirmation before every keybinding is reset.

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let theme = app.theme;
    let rect = card::centred(area, 62, 11);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Reset keybindings ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let count = app.config.keys.len();
    let plural = if count == 1 { "" } else { "s" };
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "Reset every keybinding?",
            Style::default()
                .fg(theme.fg)
                .bg(theme.bg)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("This clears {count} custom binding{plural} and restores the defaults."),
            Style::default().fg(theme.fg).bg(theme.bg),
        )),
        Line::from(Span::styled(
            "Project files are not touched.",
            Style::default().fg(theme.dim).bg(theme.bg),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("Enter reset", Style::default().fg(theme.err).bg(theme.bg)),
            Span::styled("      ", Style::default().bg(theme.bg)),
            Span::styled("Esc cancel", Style::default().fg(theme.dim).bg(theme.bg)),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .style(Style::default().bg(theme.bg)),
        inner,
    );
}
