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

struct Row {
    heading: Option<&'static str>,
    keys: String,
    title: String,
}

pub fn content(keymap: &Keymap, width: usize) -> Vec<Line<'static>> {
    let mut rows: Vec<Row> = Vec::new();

    for (category, label) in GROUPS {
        let specs: Vec<_> = REGISTRY
            .iter()
            .filter(|spec| spec.category == category)
            .collect();
        if specs.is_empty() {
            continue;
        }

        rows.push(Row {
            heading: Some(label),
            keys: String::new(),
            title: String::new(),
        });
        for spec in specs {
            let keys = keymap
                .keys_for(spec.id)
                .iter()
                .map(|chord| format_chord(*chord))
                .collect::<Vec<_>>()
                .join(", ");
            rows.push(Row {
                heading: None,
                keys,
                title: spec.title.to_string(),
            });
        }
    }

    let key_width = rows
        .iter()
        .filter(|row| row.heading.is_none())
        .map(|row| row.keys.chars().count())
        .max()
        .unwrap_or(0)
        .min(KEY_WIDTH.max(24));
    let title_width = rows
        .iter()
        .filter(|row| row.heading.is_none())
        .map(|row| row.title.chars().count())
        .max()
        .unwrap_or(0)
        .min(width.saturating_sub(key_width + 2));
    let block = (key_width + 2 + title_width).min(width);
    let left = width.saturating_sub(block) / 2;

    let mut lines = Vec::new();
    let mut last_heading = None;
    for row in rows {
        if let Some(heading) = row.heading {
            if last_heading.is_some() {
                lines.push(Line::from(""));
            }
            last_heading = Some(heading);
            let pad = width.saturating_sub(heading.chars().count()) / 2;
            lines.push(Line::from(Span::styled(
                format!("{}{}", " ".repeat(pad), heading),
                Style::default().add_modifier(Modifier::BOLD),
            )));
            continue;
        }
        let key_pad = key_width.saturating_sub(row.keys.chars().count());
        let title: String = row.title.chars().take(title_width).collect();
        lines.push(Line::from(format!(
            "{}{}{}  {title}",
            " ".repeat(left),
            " ".repeat(key_pad),
            row.keys
        )));
    }

    if !keymap.conflicts().is_empty() {
        lines.push(Line::from(""));
        let heading = "Conflicts";
        let pad = width.saturating_sub(heading.len()) / 2;
        lines.push(Line::from(Span::styled(
            format!("{}{heading}", " ".repeat(pad)),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for conflict in keymap.conflicts() {
            let pad = width.saturating_sub(conflict.chars().count()) / 2;
            lines.push(Line::from(format!("{}{conflict}", " ".repeat(pad))));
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
    let inner = card::frame_centred(frame, rect, title, &theme);

    let [content_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);

    let lines = content(&app.keymap, usize::from(content_area.width));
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
            " Esc close   j/k scroll",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(ratatui::layout::Alignment::Center)
        .style(Style::default().bg(theme.bg)),
        footer_area,
    );
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn the_table_is_centred() {
        let keymap = Keymap::build(&BTreeMap::new());
        let lines = content(&keymap, 82);
        let mut min = usize::MAX;
        let mut max = 0;
        for line in &lines {
            let text: String = line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect();
            let trimmed = text.trim();
            if !trimmed.contains("  ") {
                continue;
            }
            let start = text.len() - text.trim_start().len();
            let end = text.trim_end().len();
            min = min.min(start);
            max = max.max(end);
        }
        assert!(min != usize::MAX, "no table rows");
        let centre = usize::midpoint(min, max);
        assert!(
            (i32::try_from(centre).unwrap() - 41).abs() <= 2,
            "table centre {centre}"
        );
    }
}
