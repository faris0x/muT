// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Rendering: the framed editor, the inspector and the status line.

pub mod card;
pub mod editor;
pub mod help;
pub mod inspector;
pub mod palette;
pub mod status;
pub mod syntax;
pub mod theme;
pub mod title;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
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
    let [preview_area, _] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    preview_area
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

    blank_title(app, frame, &theme);
    status::render(app, frame, status_area, &theme);

    if let Some(overlay) = app.overlay() {
        card::dim(frame, area);
        match overlay {
            Overlay::Palette(state) => palette::render(app, frame, area, state),
            Overlay::Help(state) => help::render(app, frame, area, state),
        }
    }
}

/// Clear the border line under the rendered title, so it does not strike
/// through the glyphs. The transparent parts of the image then show the frame
/// background.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn blank_title(app: &App, frame: &mut Frame, theme: &Theme) {
    if app.title_image.is_none() || !crate::term::kitty::available() {
        return;
    }
    let Some(image) = app.title_image.as_ref() else {
        return;
    };
    let (cell_width, cell_height) = crate::term::cell_size();
    let aspect = image.width as f32 / image.height.max(1) as f32;
    let max = app.width.saturating_sub(2);
    let columns = (aspect * (f32::from(cell_height) / f32::from(cell_width.max(1))))
        .round()
        .clamp(4.0, f32::from(max)) as u16;
    let area = Rect::new(1, 0, columns.min(max), 1);
    frame.render_widget(
        Paragraph::new(" ".repeat(usize::from(area.width))).style(Style::default().bg(theme.bg)),
        area,
    );
}

fn render_editor_pane(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let focused = app.focus == Focus::Editor;
    let title = if app.title_image.is_some() && crate::term::kitty::available() {
        Line::default()
    } else {
        Line::from(vec![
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
        ])
    };

    let block = Block::bordered()
        .title(title)
        .border_style(Style::default().fg(if focused { theme.accent } else { theme.border }))
        .style(Style::default().bg(theme.bg));
    let inner = block.inner(area);

    frame.render_widget(block, area);
    editor::render(app, frame, inner, theme);
}
