// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The settings card. Values persist to the user config only; no project file
//! is ever written from here.

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use crate::app::{App, Overlay, SettingsState};
use crate::commands::keymap::format_chord;
use crate::commands::REGISTRY;
use crate::ui::card;
use crate::ui::theme;

const TABS: [&str; 5] = ["About", "Editor", "Build", "Appearance", "Keys"];
pub const GITHUB_URL: &str = "https://github.com/faris0x/muT";
const LOGO_ROWS_MAX: u16 = 6;
const ABOUT_TEXT_ROWS: u16 = 5;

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

    match state.tab {
        0 => render_about(app, frame, content_area),
        4 => render_keys(app, frame, content_area, state),
        _ => render_values(app, frame, content_area, state),
    }

    let footer = if let Some(id) = &state.capture {
        format!(" Press a key for {id}   Esc cancel ")
    } else if state.tab == 4 {
        " Enter rebind   ↑/↓ select   Tab section   Esc close".to_string()
    } else if state.tab == 0 {
        " g GitHub   Tab section   Esc close".to_string()
    } else {
        " Tab section   ↑/↓ field   ←/→ or Enter change   Esc close".to_string()
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            footer,
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        footer_area,
    );
}

fn render_about(app: &App, frame: &mut Frame, area: Rect) {
    let theme = app.theme;
    let base = Style::default().bg(theme.bg);
    let logo_style = Style::default()
        .fg(theme.accent)
        .bg(theme.bg)
        .add_modifier(Modifier::BOLD);
    let mut lines = Vec::new();
    if app.logo.is_some() || app.logo_pending {
        for _ in 0..logo_rows(area) {
            lines.push(Line::from(""));
        }
    } else {
        lines.push(Line::from(Span::styled("╭──────╮", logo_style)));
        lines.push(Line::from(Span::styled("│  μT  │", logo_style)));
        lines.push(Line::from(Span::styled("╰──────╯", logo_style)));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("Version {}", env!("CARGO_PKG_VERSION")),
        Style::default().fg(theme.fg).bg(theme.bg),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Made with ", Style::default().fg(theme.fg).bg(theme.bg)),
        Span::styled(
            "<3",
            Style::default()
                .fg(Color::Rgb(0xFF, 0xC5, 0xD3))
                .bg(theme.bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            " by Faris Alfarhan",
            Style::default().fg(theme.fg).bg(theme.bg),
        ),
    ]));
    lines.push(Line::from(Span::styled(
        "Licensed AGPL-3.0 only",
        Style::default().fg(theme.fg).bg(theme.bg),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        GITHUB_URL,
        Style::default()
            .fg(theme.accent)
            .bg(theme.bg)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
    )));

    let (block, _) = about_layout(area);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .style(base),
        block,
    );

    let copyright = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "Copyright © 2026 Faris Alfarhan",
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .alignment(Alignment::Center)
        .style(base),
        copyright,
    );
}

/// How many logo rows the current card can afford.
fn logo_rows(area: Rect) -> u16 {
    LOGO_ROWS_MAX
        .min(area.height.saturating_sub(ABOUT_TEXT_ROWS))
        .max(1)
}

/// The centred About block and the rows reserved for the logo image.
fn about_layout(area: Rect) -> (Rect, Rect) {
    let rows = logo_rows(area);
    let height = rows + ABOUT_TEXT_ROWS;
    let top = area.y + area.height.saturating_sub(height + 1) / 2;
    let block = Rect {
        x: area.x,
        y: top,
        width: area.width,
        height: height.min(area.height),
    };
    let logo = Rect {
        x: area.x,
        y: top,
        width: area.width,
        height: rows.min(block.height),
    };
    (block, logo)
}

/// Where the typeset logo goes, when the About tab is on screen.
pub fn about_logo_rect(app: &App) -> Option<Rect> {
    let Overlay::Settings(state) = app.overlay()? else {
        return None;
    };
    if state.tab != 0 {
        return None;
    }
    let area = Rect::new(0, 0, app.width, app.height);
    let rect = card::centred(area, 84, area.height.saturating_mul(3) / 5);
    let inner = Block::bordered().inner(rect);
    let [_, _, content, _] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let (_, logo) = about_layout(content);
    Some(logo)
}

#[allow(clippy::too_many_lines)]
fn render_values(app: &App, frame: &mut Frame, area: Rect, state: &SettingsState) {
    let theme = app.theme;
    let base = Style::default().bg(theme.bg);
    let row = |index: usize, label: &str, value: String| {
        let selected = index == state.field;
        let style = if selected {
            Style::default()
                .fg(theme.accent)
                .bg(theme.selection_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.fg).bg(theme.bg)
        };
        let marker = if selected { "›" } else { " " };
        Line::from(Span::styled(
            format!(" {marker} {label:<20} {value}"),
            style,
        ))
    };
    let lines = match state.tab {
        1 => vec![
            Line::from(""),
            row(
                0,
                "Tab width",
                format!("{} spaces", app.config.editor.tab_width),
            ),
            row(
                1,
                "Scrolloff",
                format!("{} rows", app.config.editor.scrolloff),
            ),
            row(
                2,
                "Suggestions",
                if app.config.editor.suggestions {
                    "on".to_string()
                } else {
                    "off".to_string()
                },
            ),
            row(
                3,
                "Ghost text",
                if app.config.editor.ghost_text {
                    "on".to_string()
                } else {
                    "off".to_string()
                },
            ),
            row(
                4,
                "Auto-save",
                if app.config.editor.auto_save {
                    "on".to_string()
                } else {
                    "off".to_string()
                },
            ),
            row(
                5,
                "Crash recovery",
                if app.config.editor.recovery {
                    "on".to_string()
                } else {
                    "off".to_string()
                },
            ),
            row(
                6,
                "Auto-save delay",
                format!("{} ms", app.config.editor.auto_save_ms),
            ),
            Line::from(""),
            Line::from(Span::styled(
                format!("  {}", description(1, state.field)),
                Style::default().fg(theme.dim).bg(theme.bg),
            )),
            Line::from(Span::styled(
                "  Changes apply at once and save to the user config.",
                Style::default().fg(theme.dim).bg(theme.bg),
            )),
        ],
        2 => vec![
            Line::from(""),
            row(
                0,
                "Automatic build",
                if app.config.build.auto {
                    "on".to_string()
                } else {
                    "off".to_string()
                },
            ),
            row(1, "Delay", format!("{} ms", app.config.build.delay_ms)),
            Line::from(format!(
                "    Engine: {}  (from mutproject.toml)",
                app.project
                    .as_ref()
                    .map_or("pdflatex", |project| project.manifest.engine.name())
            )),
            Line::from(""),
            Line::from(Span::styled(
                format!("  {}", description(2, state.field)),
                Style::default().fg(theme.dim).bg(theme.bg),
            )),
            Line::from(Span::styled(
                "  Shell escape, engine and entrypoints live in mutproject.toml.",
                Style::default().fg(theme.dim).bg(theme.bg),
            )),
        ],
        _ => {
            let mut lines = vec![
                Line::from(""),
                row(0, "Theme", app.config.theme.name.clone()),
            ];
            lines.push(Line::from(""));
            for name in theme::NAMES {
                let style = if name == app.config.theme.name {
                    Style::default()
                        .fg(theme.accent)
                        .bg(theme.bg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.dim).bg(theme.bg)
                };
                lines.push(Line::from(Span::styled(format!("    {name}"), style)));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!("  {}", description(3, state.field)),
                Style::default().fg(theme.dim).bg(theme.bg),
            )));
            lines
        }
    };
    frame.render_widget(Paragraph::new(lines).style(base), area);
}

fn description(tab: usize, field: usize) -> &'static str {
    match (tab, field) {
        (1, 0) => "Spaces inserted by Tab and shown for a tab character.",
        (1, 1) => "Rows kept above and below the cursor while scrolling.",
        (1, 2) => "Show the context-aware completion popup while typing.",
        (1, 3) => "Show the dim completion suffix after the cursor.",
        (1, 4) => "Save buffers with a path after a quiet pause.",
        (1, 5) => "Write crash snapshots and offer them at the next start.",
        (1, 6) => "Quiet time before an automatic save, in milliseconds.",
        (2, 0) => "Rebuild the document automatically after edits.",
        (2, 1) => "Quiet time before an automatic build, in milliseconds.",
        (3, _) => "Colour theme. Left and Right cycle it immediately.",
        _ => "Changes apply at once and save to the user config.",
    }
}

fn render_keys(app: &App, frame: &mut Frame, area: Rect, state: &SettingsState) {
    let theme = app.theme;
    let base = Style::default().bg(theme.bg);
    let [header_area, list_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(area);
    let visible = usize::from(list_area.height);
    let width = usize::from(list_area.width);
    let key_width = REGISTRY
        .iter()
        .map(|spec| {
            app.keymap
                .keys_for(spec.id)
                .iter()
                .map(|chord| format_chord(*chord))
                .collect::<Vec<_>>()
                .join(", ")
                .chars()
                .count()
        })
        .max()
        .unwrap_or(0)
        .min(28);
    let title_width = width.saturating_sub(key_width + 2).max(1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {:<title_width$} {:<key_width$}", "Command", "Key"),
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(base),
        header_area,
    );
    let offset = state.selected.saturating_sub(visible.saturating_sub(1));
    let mut lines = Vec::with_capacity(visible);
    for (index, spec) in REGISTRY.iter().enumerate().skip(offset).take(visible) {
        let selected = index == state.selected;
        let background = if selected {
            theme.selection_bg
        } else {
            theme.bg
        };
        let keys = app
            .keymap
            .keys_for(spec.id)
            .iter()
            .map(|chord| format_chord(*chord))
            .collect::<Vec<_>>()
            .join(", ");
        let title: String = spec.title.chars().take(title_width).collect();
        let text = format!(" {title:<title_width$} {keys}");
        let text: String = text.chars().take(width).collect();
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(theme.fg).bg(background),
        )));
    }
    frame.render_widget(Paragraph::new(lines).style(base), list_area);
}
