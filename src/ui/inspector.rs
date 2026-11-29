// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The inspector: problems and the build log.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use crate::app::{App, Focus, InspectorTab};
use crate::tex::Severity;
use crate::ui::theme::Theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let focused = app.focus == Focus::Inspector;
    let border = if focused { theme.accent } else { theme.border };

    let problems = match app.problems.len() {
        0 => " Problems ".to_string(),
        count => format!(" Problems {count} "),
    };
    let preview = if app.preview.pages == 0 {
        " Preview ".to_string()
    } else {
        format!(" Preview {}/{} ", app.preview.page + 1, app.preview.pages)
    };
    let mut title = Vec::new();
    for (index, (label, tab)) in [
        (problems.as_str(), InspectorTab::Problems),
        (" Log ", InspectorTab::Log),
        (preview.as_str(), InspectorTab::Preview),
    ]
    .into_iter()
    .enumerate()
    {
        if index > 0 {
            title.push(Span::styled("│", Style::default().fg(theme.border)));
        }
        let style = if app.inspector.tab == tab {
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.dim)
        };
        title.push(Span::styled(label.to_string(), style));
    }

    let block = Block::bordered()
        .title(Line::from(title))
        .border_style(Style::default().fg(border))
        .style(Style::default().bg(theme.bg));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [content_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);

    match app.inspector.tab {
        InspectorTab::Problems => render_problems(app, frame, content_area, theme),
        InspectorTab::Log => render_log(app, frame, content_area, theme),
        InspectorTab::Preview => render_preview(app, frame, content_area, theme),
    }

    let hint = match app.inspector.tab {
        InspectorTab::Problems => " j/k select  Enter jump  Esc editor",
        InspectorTab::Log => " j/k scroll  Esc editor",
        InspectorTab::Preview => " +/- zoom  n/p page  arrows pan  i invert  Esc",
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            hint,
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        footer_area,
    );
}

fn render_problems(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    if app.problems.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No problems",
                Style::default().fg(theme.dim).bg(theme.bg),
            )))
            .style(Style::default().bg(theme.bg)),
            area,
        );
        return;
    }

    let visible = usize::from(area.height);
    let offset = app
        .inspector
        .selected
        .saturating_sub(visible.saturating_sub(1));
    let width = usize::from(area.width);
    let mut lines = Vec::with_capacity(visible);

    for (index, problem) in app.problems.iter().enumerate().skip(offset).take(visible) {
        let selected = index == app.inspector.selected && app.focus == Focus::Inspector;
        let background = if selected {
            theme.selection_bg
        } else {
            theme.bg
        };
        let colour = match problem.severity {
            Severity::Error => theme.err,
            Severity::Warning => theme.warn,
        };
        let message = problem
            .message
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(width.saturating_sub(9))
            .collect::<String>();
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:>5} ", problem.line + 1),
                Style::default().fg(theme.dim).bg(background),
            ),
            Span::styled(message, Style::default().fg(colour).bg(background)),
        ]));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        area,
    );
}

fn render_log(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    if app.build_log.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No builds yet",
                Style::default().fg(theme.dim).bg(theme.bg),
            )))
            .style(Style::default().bg(theme.bg)),
            area,
        );
        return;
    }

    let visible = usize::from(area.height);
    let total = app.build_log.len();
    let end = total.saturating_sub(app.inspector.log_scroll).min(total);
    let start = end.saturating_sub(visible);
    let width = usize::from(area.width);

    let mut lines = Vec::with_capacity(end - start);
    for line in &app.build_log[start..end] {
        let colour = if line.starts_with('!') {
            theme.err
        } else if line.contains("Warning") {
            theme.warn
        } else {
            theme.dim
        };
        let text: String = line.chars().take(width.saturating_sub(1)).collect();
        lines.push(Line::from(Span::styled(
            format!(" {text}"),
            Style::default().fg(colour).bg(theme.bg),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        area,
    );
}

fn render_preview(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let message = if app.preview.pdf.is_none() {
        " No preview yet. Build with Ctrl+B."
    } else if let Some(error) = &app.preview.error {
        error.as_str()
    } else if app.preview.image.is_none() {
        " Rendering…"
    } else {
        ""
    };
    let colour = if app.preview.error.is_some() {
        theme.err
    } else {
        theme.dim
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            message,
            Style::default().fg(colour).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        area,
    );
}
