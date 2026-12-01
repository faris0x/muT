// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The file dialog: a directory list and a name.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;
use crate::fs::fileops::{FileDialogState, FileMode};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &FileDialogState) {
    let theme = app.theme;
    let rect = card::centred(area, 84, area.height.saturating_mul(3) / 5);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            state.mode.title(),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [directory_area, input_area, rule_area, list_area, footer_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let base = Style::default().bg(theme.bg);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {}", state.directory.display()),
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(base),
        directory_area,
    );

    let input_style = Style::default()
        .fg(theme.fg)
        .bg(theme.selection_bg)
        .add_modifier(Modifier::BOLD);
    let input = format!(" {}{}", marker(state.mode), state.input);
    let input_width = u16::try_from(input.chars().count()).unwrap_or(u16::MAX);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(input, input_style))).style(base),
        input_area,
    );
    frame.set_cursor_position((
        (input_area.x + input_width).min(input_area.x + input_area.width.saturating_sub(1)),
        input_area.y,
    ));

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "─".repeat(usize::from(rule_area.width)),
            Style::default().fg(theme.border).bg(theme.bg),
        )))
        .style(base),
        rule_area,
    );

    let visible = usize::from(list_area.height);
    let offset = state.selected.saturating_sub(visible.saturating_sub(1));
    let mut lines = Vec::with_capacity(visible);
    for (index, entry) in state.entries.iter().enumerate().skip(offset).take(visible) {
        let selected = index == state.selected;
        let style = if selected {
            Style::default()
                .fg(theme.accent)
                .bg(theme.selection_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.fg).bg(theme.bg)
        };
        let marker = if selected { "› " } else { "  " };
        let suffix = if entry.is_dir { "/" } else { "" };
        let text = format!(" {marker}{}{suffix}", entry.name);
        let text: String = text.chars().take(usize::from(list_area.width)).collect();
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines).style(base), list_area);

    let footer = match state.mode {
        FileMode::SaveAs => " Enter save   Tab complete   ← parent   Esc cancel",
        FileMode::Open => " Enter open   Tab complete   ← parent   Esc cancel",
        FileMode::NewFile | FileMode::NewFolder => {
            " Enter create   Tab complete   ← parent   Esc cancel"
        }
        FileMode::Rename => " Enter rename   Tab complete   ← parent   Esc cancel",
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            footer,
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(ratatui::layout::Alignment::Center)
        .style(base),
        footer_area,
    );
}

fn marker(mode: FileMode) -> &'static str {
    match mode {
        FileMode::SaveAs => "save as: ",
        FileMode::Open => "open: ",
        FileMode::NewFile => "new file: ",
        FileMode::NewFolder => "new folder: ",
        FileMode::Rename => "rename: ",
    }
}
