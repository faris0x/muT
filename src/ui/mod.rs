// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Rendering: the framed editor, the status line and the theme.

pub mod card;
pub mod editor;
pub mod help;
pub mod palette;
pub mod status;
pub mod syntax;
pub mod theme;

use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;
use ratatui::Frame;

use crate::app::{App, Overlay};

pub fn render(app: &App, frame: &mut Frame) {
    let area = frame.area();
    let theme = app.theme;

    let [editor_area, status_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

    let title = Line::from(vec![
        Span::styled(
            " μT ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{} ", env!("CARGO_PKG_VERSION")),
            Style::default().fg(theme.dim),
        ),
    ]);

    let block = Block::bordered()
        .title(title)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.bg));
    let inner = block.inner(editor_area);

    frame.render_widget(block, editor_area);
    editor::render(app, frame, inner, &theme);
    status::render(app, frame, status_area, &theme);

    if let Some(overlay) = app.overlay() {
        card::dim(frame, area);
        match overlay {
            Overlay::Palette(state) => palette::render(app, frame, area, state),
            Overlay::Help(state) => help::render(app, frame, area, state),
        }
    }
}
