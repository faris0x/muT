// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The generated keybinding card. Every row comes from the command registry
//! and the resolved keymap, so it cannot drift from what the editor does.

use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, HelpState};
use crate::commands::{keymap::format_chord, Category, Keymap, REGISTRY};
use crate::ui::card;

const GROUPS: [(Category, &str); 7] = [
    (Category::App, "Application"),
    (Category::File, "File"),
    (Category::Edit, "Edit"),
    (Category::View, "View"),
    (Category::Build, "Build"),
    (Category::Navigate, "Navigation"),
    (Category::Select, "Selection"),
];

const KEY_WIDTH: usize = 20;

pub fn content(keymap: &Keymap) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    for (category, label) in GROUPS {
        let specs: Vec<_> = REGISTRY
            .iter()
            .filter(|spec| spec.category == category)
            .collect();
        if specs.is_empty() {
            continue;
        }

        if !lines.is_empty() {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            format!("  {label}"),
            Style::default().add_modifier(Modifier::BOLD),
        )));

        for spec in specs {
            let keys = keymap
                .keys_for(spec.id)
                .iter()
                .map(|chord| format_chord(*chord))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(Line::from(vec![
                Span::raw(format!("  {keys:<KEY_WIDTH$}")),
                Span::raw(spec.title),
            ]));
        }
    }

    if !keymap.conflicts().is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "  Conflicts",
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for conflict in keymap.conflicts() {
            lines.push(Line::from(format!("  {conflict}")));
        }
    }

    lines
}

pub fn render(app: &App, frame: &mut Frame, area: ratatui::layout::Rect, state: &HelpState) {
    let theme = app.theme;
    let rect = card::centred(area, 84, area.height.saturating_mul(3) / 4);
    let title = Line::from(Span::styled(
        " Keybindings ",
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    ));
    let inner = card::frame(frame, rect, title, &theme);

    let [content_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);

    let lines = content(&app.keymap);
    let visible = usize::from(content_area.height);
    let scroll = state.scroll.min(lines.len().saturating_sub(visible));
    let shown: Vec<Line> = lines
        .into_iter()
        .skip(scroll)
        .take(visible)
        .map(|line| line.style(Style::default().fg(theme.fg).bg(theme.bg)))
        .collect();

    frame.render_widget(
        Paragraph::new(shown).style(Style::default().bg(theme.bg)),
        content_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Esc close   ↑/↓ scroll   PgUp/PgDn scroll",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        footer_area,
    );
}
