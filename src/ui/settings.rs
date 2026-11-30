// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The settings card. A scaffold: it reads the live configuration and the
//! project, and the tabs explain where each value is edited.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, SettingsState};
use crate::ui::card;

const TABS: [&str; 5] = ["About", "Editor", "Build", "Appearance", "Keys"];

pub fn render(app: &App, frame: &mut Frame, area: Rect, state: &SettingsState) {
    let theme = app.theme;
    let rect = card::centred(area, 84, area.height.saturating_mul(3) / 5);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Settings ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        &theme,
    );
    let [tabs_area, rule_area, content_area, footer_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let base = Style::default().bg(theme.bg);

    let mut tabs = Vec::new();
    for (index, label) in TABS.iter().enumerate() {
        if index > 0 {
            tabs.push(Span::styled(" │ ", Style::default().fg(theme.border)));
        }
        let style = if index == state.tab {
            Style::default()
                .fg(theme.accent)
                .bg(theme.bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.dim).bg(theme.bg)
        };
        tabs.push(Span::styled(format!(" {label} "), style));
    }
    frame.render_widget(
        Paragraph::new(Line::from(tabs))
            .alignment(Alignment::Center)
            .style(base),
        tabs_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "─".repeat(usize::from(rule_area.width)),
            Style::default().fg(theme.border).bg(theme.bg),
        )))
        .style(base),
        rule_area,
    );

    let lines = content(app, state.tab);
    let visible = usize::from(content_area.height);
    let scroll = state.scroll.min(lines.len().saturating_sub(visible));
    let shown: Vec<Line> = lines
        .into_iter()
        .skip(scroll)
        .take(visible)
        .map(|line| line.style(Style::default().fg(theme.fg).bg(theme.bg)))
        .collect();
    frame.render_widget(Paragraph::new(shown).style(base), content_area);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " ←/→ tab   j/k scroll   Esc close",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        footer_area,
    );
}

fn content(app: &App, tab: usize) -> Vec<Line<'static>> {
    match tab {
        0 => {
            let (root, entry) = app.project.as_ref().map_or_else(
                || ("no project open".to_string(), String::new()),
                |project| {
                    (
                        project.root.display().to_string(),
                        project.manifest.default.clone(),
                    )
                },
            );
            vec![
                Line::from(""),
                Line::from(format!("  μT {}", env!("CARGO_PKG_VERSION"))),
                Line::from("  A terminal LaTeX studio."),
                Line::from(""),
                Line::from("  Engine: PhiTeX, embedded. No TeX installation needed."),
                Line::from(format!("  Project: {root}")),
                Line::from(if entry.is_empty() {
                    "  Entrypoint: none".to_string()
                } else {
                    format!("  Entrypoint: {entry}")
                }),
                Line::from(""),
                Line::from("  License: open Extra: License from the command palette."),
            ]
        }
        1 => vec![
            Line::from(""),
            Line::from(format!(
                "  Tab width: {} spaces",
                app.config.editor.tab_width
            )),
            Line::from(format!("  Scrolloff: {} rows", app.config.editor.scrolloff)),
            Line::from(""),
            Line::from("  Edit these in the config file below, then restart."),
            Line::from(format!(
                "  {}",
                crate::config::paths::config_file().display()
            )),
        ],
        2 => vec![
            Line::from(""),
            Line::from(format!(
                "  Automatic build: {}",
                if app.config.build.auto { "on" } else { "off" }
            )),
            Line::from(format!("  Build delay: {} ms", app.config.build.delay_ms)),
            Line::from(format!("  TeX files: {}", app.config.tex.files)),
            Line::from(""),
            Line::from("  Shell escape comes from mutproject.toml, per project."),
            Line::from("  Build output goes to build/<stem>.pdf."),
        ],
        3 => vec![
            Line::from(""),
            Line::from(format!("  Theme: {}", app.config.theme.name)),
            Line::from(""),
            Line::from("  Available themes: frost, ember, paper."),
            Line::from("  Edit [theme] name in the config file, then restart."),
        ],
        _ => vec![
            Line::from(""),
            Line::from("  Bindings live in the config file:"),
            Line::from(format!(
                "  {}",
                crate::config::paths::config_file().display()
            )),
            Line::from(""),
            Line::from("  Every action is a command; the palette lists them."),
            Line::from("  F1 shows the resolved keybindings."),
            Line::from("  Editor: Esc opens this page. Inspector: Esc returns to the editor."),
        ],
    }
}
