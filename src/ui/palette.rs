// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The command palette.

use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, PaletteState};
use crate::commands::keymap::format_chord;
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: ratatui::layout::Rect, state: &PaletteState) {
    let theme = app.theme;
    let rect = card::centred(area, 68, area.height.saturating_sub(2).min(18));
    let title = Line::from(Span::styled(
        " Command ",
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    ));
    let inner = card::frame(frame, rect, title, &theme);

    let [input_area, rule_area, list_area, footer_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" > ", Style::default().fg(theme.accent).bg(theme.bg)),
            Span::styled(
                state.input.clone(),
                Style::default().fg(theme.fg).bg(theme.bg),
            ),
        ]))
        .style(Style::default().bg(theme.bg)),
        input_area,
    );
    let cursor_x = input_area.x + 3 + u16::try_from(state.input.chars().count()).unwrap_or(0);
    frame.set_cursor_position((
        cursor_x.min(input_area.x + input_area.width.saturating_sub(1)),
        input_area.y,
    ));

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "─".repeat(usize::from(rule_area.width)),
            Style::default().fg(theme.border).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        rule_area,
    );

    let visible = usize::from(list_area.height);
    let offset = state.selected.saturating_sub(visible.saturating_sub(1));
    let width = usize::from(list_area.width);

    let mut rows: Vec<Line> = Vec::with_capacity(visible);
    if state.entries.is_empty() {
        rows.push(Line::from(Span::styled(
            " no matching command",
            Style::default().fg(theme.dim).bg(theme.bg),
        )));
    }

    for (index, spec) in state.entries.iter().enumerate().skip(offset).take(visible) {
        let keys = app
            .keymap
            .keys_for(spec.id)
            .iter()
            .map(|chord| format_chord(*chord))
            .collect::<Vec<_>>()
            .join(" / ");
        let selected = index == state.selected;
        let style = if selected {
            Style::default().fg(theme.fg).bg(theme.selection_bg)
        } else {
            Style::default().fg(theme.fg).bg(theme.bg)
        };
        rows.push(Line::from(Span::styled(
            command_row(spec.title, &keys, width),
            style,
        )));
    }

    frame.render_widget(
        Paragraph::new(rows).style(Style::default().bg(theme.bg)),
        list_area,
    );

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " ↑/↓ select   Enter run   Esc close",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        footer_area,
    );
}

fn command_row(title: &str, keys: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let key_width = keys.chars().count();
    let spare = width.saturating_sub(2 + key_width);
    let title = title.chars().take(spare).collect::<String>();
    let padding = spare.saturating_sub(title.chars().count());
    let mut row = format!(" {title}{}", " ".repeat(padding));
    if !keys.is_empty() && key_width + 1 < width {
        row.push(' ');
        row.push_str(keys);
    }
    row
}
