// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The open-buffer picker.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, BufferListState};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &BufferListState) {
    let theme = app.theme;
    let rect = card::centred(area, 72, area.height.saturating_mul(2) / 3);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Buffers ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [list_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let base = Style::default().bg(theme.bg);
    let entries = app.buffer_entries();
    let visible = usize::from(list_area.height);
    let offset = state.selected.saturating_sub(visible.saturating_sub(1));
    let mut lines = Vec::with_capacity(visible);
    for (index, entry) in entries.iter().enumerate().skip(offset).take(visible) {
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
        let modified = if entry.modified { " •" } else { "" };
        let active = if entry.active { " (active)" } else { "" };
        let text = format!(" {marker}{}{modified}{active}", entry.name);
        let text: String = text.chars().take(usize::from(list_area.width)).collect();
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines).style(base), list_area);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Enter switch   ↑/↓ select   Esc close",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(ratatui::layout::Alignment::Center)
        .style(base),
        footer_area,
    );
}
