// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, BuildState};
use crate::doc::bidi;
use crate::ui::theme::Theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let full = format!(
        "Ln {}:{}   {}%   Ctrl+Q ",
        app.cursor.line + 1,
        app.cursor.col + 1,
        app.position_percent()
    );
    let right = if full.chars().count() + 2 > usize::from(area.width) / 2 {
        format!("Ln {}:{} ", app.cursor.line + 1, app.cursor.col + 1)
    } else {
        full
    };
    let right_width = u16::try_from(right.chars().count()).unwrap_or(u16::MAX);

    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(right_width)]).areas(area);

    let base = Style::default().bg(theme.border);

    if let Some(prompt) = app.prompt() {
        render_prompt(prompt, frame, left_area, theme);
    } else {
        render_normal(app, frame, left_area, theme);
    }

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(right, base.fg(theme.dim))))
            .style(base)
            .right_aligned(),
        right_area,
    );
}

fn render_normal(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let base = Style::default().bg(theme.border);
    let name = app.image.as_ref().map_or_else(
        || app.buffer.display_name().clone(),
        |image| image.name.clone(),
    );
    let left_width = usize::from(area.width.saturating_sub(2));
    let name = if name.chars().count() > left_width {
        if left_width <= 1 {
            String::new()
        } else {
            let mut short: String = name.chars().take(left_width - 1).collect();
            short.push('…');
            short
        }
    } else {
        name
    };
    let mut spans = vec![Span::styled(format!(" {name} "), base.fg(theme.fg))];

    if let Some(git) = &app.git_status {
        spans.push(Span::styled(
            format!(" {} ", git.branch),
            base.fg(theme.accent),
        ));
        if git.ahead > 0 || git.behind > 0 {
            spans.push(Span::styled(
                format!("+{} -{} ", git.ahead, git.behind),
                base.fg(theme.dim),
            ));
        }
    }

    if app.buffer.modified() {
        spans.push(Span::styled(
            "•",
            Style::default()
                .fg(theme.warn)
                .bg(theme.border)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(" ", base));
    }

    if let Some((title, kind)) = breadcrumb(app) {
        spans.push(Span::styled(
            format!(" {kind} {title} "),
            base.fg(theme.dim),
        ));
    }

    if let Some(project) = &app.project {
        if app.buffer.path() != Some(project.default_entrypoint().as_path()) {
            spans.push(Span::styled(
                format!(" {} ", project.manifest.default),
                base.fg(theme.dim),
            ));
        }
    }

    if let Some(message) = app.message() {
        spans.push(Span::styled(format!(" {message} "), base.fg(theme.dim)));
    }

    match &app.build {
        BuildState::Building { .. } => spans.push(Span::styled(
            " building ",
            base.fg(theme.warn).add_modifier(Modifier::BOLD),
        )),
        BuildState::Ok { elapsed, .. } => spans.push(Span::styled(
            format!(" {} ms ", elapsed.as_millis()),
            base.fg(theme.ok),
        )),
        BuildState::Failed { errors, .. } => spans.push(Span::styled(
            format!(" {errors} err "),
            base.fg(theme.err).add_modifier(Modifier::BOLD),
        )),
        BuildState::Idle => {}
    }

    frame.render_widget(Paragraph::new(Line::from(spans)).style(base), area);
}

/// The section the cursor is inside, from the outline.
fn breadcrumb(app: &App) -> Option<(String, &'static str)> {
    let path = app.buffer.path()?;
    let item = app
        .outline
        .iter()
        .rev()
        .find(|item| item.file == path && item.line <= app.cursor.line && item.level < 5)?;
    let mut title = item.title.clone();
    let width = usize::from(app.width).saturating_div(4).max(8);
    if title.chars().count() > width {
        title = title
            .chars()
            .take(width.saturating_sub(1))
            .collect::<String>()
            + "…";
    }
    Some((bidi::display_text(&title), item.kind.label()))
}

fn render_prompt(prompt: &crate::app::Prompt, frame: &mut Frame, area: Rect, theme: &Theme) {
    let text = format!(" {}{}", prompt.label, prompt.input);
    let width = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            text,
            Style::default()
                .fg(theme.accent)
                .bg(theme.border)
                .add_modifier(Modifier::BOLD),
        )))
        .style(Style::default().bg(theme.border)),
        area,
    );
    frame.set_cursor_position((
        (area.x + width).min(area.x + area.width.saturating_sub(1)),
        area.y,
    ));
}
