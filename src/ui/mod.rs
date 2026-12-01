// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Rendering: the framed editor, the inspector and the status line.

pub mod buffers;
pub mod card;
pub mod commit;
pub mod complete;
pub mod confirm;
pub mod dirty;
pub mod editor;
pub mod file_dialog;
pub mod help;
pub mod inspector;
pub mod license;
pub mod logo;
pub mod palette;
pub mod recovery;
pub mod replace;
pub mod reset;
pub mod settings;
pub mod setup;
pub mod status;
pub mod syntax;
pub mod text_card;
pub mod theme;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;
use ratatui::Frame;

use crate::app::{App, Focus, Overlay};
use crate::ui::theme::Theme;

/// The screen rect the preview image covers: the inspector's content area,
/// without its footer row.
pub fn preview_rect(app: &App) -> Rect {
    let area = Rect::new(0, 0, app.width, app.height);
    let [content_area, _] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    let width = app.inspector_width();
    if width == 0 || content_area.width <= width {
        return Rect::default();
    }
    let [_, inspector_area] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(width)]).areas(content_area);
    let inner = Block::bordered().inner(inspector_area);
    let footer = crate::ui::inspector::footer_height(app, inner.width);
    let [preview_area, _] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(footer)]).areas(inner);
    preview_area
}

/// The editor's inner rect, where the body text and the image viewer draw.
pub fn editor_rect(app: &App) -> Rect {
    let area = Rect::new(0, 0, app.width, app.height);
    let [content_area, _] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    let inspector_width = app.inspector_width();
    let editor_area = if inspector_width > 0 && content_area.width > inspector_width {
        let [editor_area, _] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(inspector_width)])
                .areas(content_area);
        editor_area
    } else {
        content_area
    };
    Block::bordered().inner(editor_area)
}

pub fn render(app: &App, frame: &mut Frame) {
    let area = frame.area();
    let theme = app.theme;

    let [content_area, status_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

    let inspector_width = app.inspector_width();
    if inspector_width > 0 && content_area.width > inspector_width {
        let [editor_area, inspector_area] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(inspector_width)])
                .areas(content_area);
        render_editor_pane(app, frame, editor_area, &theme);
        inspector::render(app, frame, inspector_area, &theme);
    } else {
        render_editor_pane(app, frame, content_area, &theme);
    }

    status::render(app, frame, status_area, &theme);

    if let Some(overlay) = app.overlay() {
        card::dim(frame, area);
        match overlay {
            Overlay::Palette(state) => palette::render(app, frame, area, state),
            Overlay::Help(state) => help::render(app, frame, area, state),
            Overlay::Text(state) => text_card::render(app, frame, area, state),
            Overlay::Commit(state) => commit::render(app, frame, area, state),
            Overlay::License(state) => license::render(app, frame, area, state),
            Overlay::Settings(state) => settings::render(app, frame, area, state),
            Overlay::ResetKeys => reset::render(app, frame, area),
            Overlay::FileDialog(state) => file_dialog::render(app, frame, area, state),
            Overlay::Confirm(state) => confirm::render(app, frame, area, state),
            Overlay::Buffers(state) => buffers::render(app, frame, area, state),
            Overlay::Dirty(state) => dirty::render(app, frame, area, state),
            Overlay::Recovery(state) => recovery::render(app, frame, area, state),
            Overlay::Replace(state) => replace::render(app, frame, area, state),
        }
    }

    if let Some(setup) = app.setup.as_ref() {
        card::dim(frame, area);
        setup::render(frame, area, setup, &theme);
    }
}

fn render_editor_pane(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let focused = app.focus == Focus::Editor;
    let version = format!(" μT {} ", env!("CARGO_PKG_VERSION"));
    let short = " μT ";
    let available = usize::from(area.width.saturating_sub(2));
    let mut title = Vec::new();
    if available >= version.chars().count() {
        title.push(Span::styled(
            " μT ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
        title.push(Span::styled(
            format!("{} ", env!("CARGO_PKG_VERSION")),
            Style::default().fg(theme.dim),
        ));
    } else if available >= short.chars().count() {
        title.push(Span::styled(
            " μT ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let block = Block::bordered()
        .title(Line::from(title))
        .border_style(Style::default().fg(if focused { theme.accent } else { theme.border }))
        .style(Style::default().bg(theme.bg));
    let inner = block.inner(area);

    frame.render_widget(block, area);
    editor::render(app, frame, inner, theme);
    complete::render_ghost(app, frame, inner, theme);
    complete::render(app, frame, inner, theme);
}
