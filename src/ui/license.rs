// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The license card: a short statement, then the full terms on request.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, LicenseState};
use crate::ui::card;

pub const TEXT: &str = include_str!("../../LICENSE");

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &LicenseState) {
    let theme = app.theme;
    let rect = card::centred(area, 88, area.height.saturating_mul(3) / 4);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " License ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [content_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let base = Style::default().bg(theme.bg);

    if state.full {
        let visible = usize::from(content_area.height);
        let max = TEXT.lines().count().saturating_sub(visible);
        let scroll = state.scroll.min(max);
        let lines: Vec<Line> = TEXT
            .lines()
            .skip(scroll)
            .take(visible)
            .map(|line| {
                Line::from(Span::styled(
                    line.to_string(),
                    Style::default().fg(theme.dim).bg(theme.bg),
                ))
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).style(base), content_area);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " Esc close   ↑/↓ scroll   PgUp/PgDn scroll   f summary",
                Style::default().fg(theme.dim).bg(theme.bg),
            )))
            .alignment(Alignment::Center)
            .style(base),
            footer_area,
        );
        return;
    }

    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("μT {}", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(theme.accent)
                .bg(theme.bg)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Free software under the GNU Affero General Public License, version 3.",
            Style::default().fg(theme.fg).bg(theme.bg),
        )),
        Line::from(Span::styled(
            "The embedded PhiTeX engine is AGPL-3.0-only as well.",
            Style::default().fg(theme.fg).bg(theme.bg),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "You may use, study, share and modify it.",
            Style::default().fg(theme.fg).bg(theme.bg),
        )),
        Line::from(Span::styled(
            "If you run a modified version as a network service, you must offer its source.",
            Style::default().fg(theme.fg).bg(theme.bg),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "f / Enter   full terms",
            Style::default().fg(theme.accent).bg(theme.bg),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .style(base),
        content_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Esc close",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        footer_area,
    );
}
