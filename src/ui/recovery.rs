// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Startup recovery card for crash snapshots.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, RecoveryState};
use crate::ui::card;

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &RecoveryState) {
    let theme = app.theme;
    let rect = card::centred(area, 78, area.height.saturating_mul(2) / 3);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Recover unsaved work ",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [list_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let base = Style::default().bg(theme.bg);
    let visible = usize::from(list_area.height);
    let offset = state.selected.saturating_sub(visible.saturating_sub(1));
    let mut lines = Vec::with_capacity(visible);
    for (index, snapshot) in state.entries.iter().enumerate().skip(offset).take(visible) {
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
        let age = age(snapshot.saved_at);
        let label = snapshot
            .path
            .as_ref()
            .map_or_else(|| snapshot.name.clone(), |path| path.display().to_string());
        let text = format!(" {marker}{label}  ({age})");
        let text: String = text.chars().take(usize::from(list_area.width)).collect();
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines).style(base), list_area);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Enter recover   a all   d discard   D discard all   Esc later",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(ratatui::layout::Alignment::Center)
        .style(base),
        footer_area,
    );
}

fn age(saved_at: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(saved_at, |duration| duration.as_secs());
    let seconds = now.saturating_sub(saved_at);
    if seconds < 60 {
        format!("{seconds}s ago")
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3600)
    } else {
        format!("{}d ago", seconds / 86_400)
    }
}
