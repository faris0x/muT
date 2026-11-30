// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The editor body: gutter, wrapped text rows, syntax colour, selection and
//! the cursor.

use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::doc::text;
use crate::ui::syntax::SynSpan;
use crate::ui::theme::Theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    if app.image.is_some() {
        let caption = Line::from(Span::styled(
            image_caption(app).unwrap_or_default(),
            Style::default().fg(theme.dim).bg(theme.bg),
        ));
        frame.render_widget(
            Paragraph::new(caption)
                .wrap(Wrap { trim: true })
                .style(Style::default().bg(theme.bg)),
            area,
        );
        return;
    }
    let gutter = app.gutter_width();
    let rows = usize::from(area.height);
    let mut lines: Vec<Line> = Vec::with_capacity(rows);
    let mut last_line = usize::MAX;
    let mut line_text = String::new();
    let number_width = usize::from(gutter.saturating_sub(2));
    let selection = app.selection_range();

    let first = app.scroll;
    let last = (app.scroll + rows).min(app.wrap.total_rows());

    for row in first..last {
        let (line, index) = app.wrap.line_of_row(row);
        if line != last_line {
            line_text = app.buffer.line_str(line);
            last_line = line;
        }

        let spans = app.wrap.rows_for_line(line);
        let span = spans[index.min(spans.len().saturating_sub(1))];

        let is_cursor_line = line == app.cursor.line;
        let background = if is_cursor_line {
            theme.cursor_line_bg
        } else {
            theme.bg
        };

        let selected_range = selection_in_row(app, selection, line, span);
        let text_spans = row_spans(app, line, &line_text, span, selected_range, background);

        let number = if index == 0 {
            format!("{:>number_width$}", line + 1)
        } else {
            format!("{:>number_width$}", "·")
        };
        let number_style = if is_cursor_line {
            Style::default().fg(theme.accent).bg(background)
        } else {
            Style::default().fg(theme.dim).bg(background)
        };
        let sign = if index == 0 {
            app.git_gutter.get(&(line + 1)).copied().unwrap_or(' ')
        } else {
            ' '
        };
        let sign_style = match sign {
            '+' => Style::default().fg(theme.ok).bg(background),
            '~' => Style::default().fg(theme.warn).bg(background),
            _ => Style::default().fg(theme.dim).bg(background),
        };

        let mut pieces = vec![
            Span::styled(number, number_style),
            Span::styled(sign.to_string(), sign_style),
            Span::styled(" ", Style::default().bg(background)),
        ];
        let mut used = usize::from(gutter);
        for piece in text_spans {
            used += piece.width;
            pieces.push(Span::styled(piece.text, piece.style));
        }

        let remaining = usize::from(area.width).saturating_sub(used);
        if remaining > 0 {
            pieces.push(Span::styled(
                " ".repeat(remaining),
                Style::default().bg(background),
            ));
        }

        lines.push(Line::from(pieces));
    }

    if lines.is_empty() {
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        area,
    );

    if app.prompt().is_some() || app.overlay().is_some() || app.focus != crate::app::Focus::Editor {
        return;
    }

    let (cursor_row, cursor_col) = app.cursor_row_col();
    if cursor_row >= app.scroll && cursor_row < app.scroll + rows {
        let x = area.x + gutter + u16::try_from(cursor_col).unwrap_or(u16::MAX);
        let y = area.y + u16::try_from(cursor_row - app.scroll).unwrap_or(u16::MAX);
        frame.set_cursor_position((
            x.min(area.x + area.width.saturating_sub(1)),
            y.min(area.y + area.height.saturating_sub(1)),
        ));
    }
}

struct Piece {
    text: String,
    width: usize,
    style: Style,
}

/// Build the styled pieces for one visual row, splitting by syntax, selection
/// and the row itself, and expanding tabs with a running column.
fn row_spans(
    app: &App,
    line: usize,
    line_text: &str,
    span: crate::doc::wrap::Row,
    selected: Option<(usize, usize)>,
    background: Color,
) -> Vec<Piece> {
    let theme = &app.theme;
    let tab_width = app.config.editor.tab_width;
    let syntax: &[SynSpan] = app.syntax.line(line);
    let (row_start, row_end) = (span.start, span.end);

    let mut edges = vec![row_start, row_end];
    if let Some((start, end)) = selected {
        edges.push(start.clamp(row_start, row_end));
        edges.push(end.clamp(row_start, row_end));
    }
    for span in syntax {
        for edge in [span.start, span.end] {
            if edge > row_start && edge < row_end {
                edges.push(edge);
            }
        }
    }
    edges.sort_unstable();
    edges.dedup();

    let mut pieces = Vec::new();
    let mut column = 0;

    for pair in edges.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start >= end {
            continue;
        }

        let mut style = syntax
            .iter()
            .find(|span| span.start <= start && start < span.end)
            .map_or_else(Style::default, |span| span.style);
        style.fg = Some(style.fg.unwrap_or(theme.fg));
        let is_selected =
            selected.is_some_and(|(sel_start, sel_end)| start >= sel_start && end <= sel_end);
        style.bg = Some(if is_selected {
            theme.selection_bg
        } else {
            background
        });

        let text = text::slice_chars(line_text, start, end);
        let (expanded, next) = text::expand_tabs_from(&text, tab_width, column);
        let width = next - column;
        column = next;

        pieces.push(Piece {
            text: expanded,
            width,
            style,
        });
    }

    pieces
}

/// Selection range for this row, in line-local character offsets.
fn selection_in_row(
    app: &App,
    selection: Option<(usize, usize)>,
    line: usize,
    span: crate::doc::wrap::Row,
) -> Option<(usize, usize)> {
    let (start, end) = selection?;
    let line_start = app.buffer.line_start_char(line);
    let line_length = app.buffer.line_char_len(line);
    let local_start = start.saturating_sub(line_start).min(line_length);
    let local_end = end.saturating_sub(line_start).min(line_length);
    let from = local_start.max(span.start);
    let to = local_end.min(span.end);
    (from < to).then_some((from, to))
}

/// The caption above an image, or `None` for a text buffer.
pub fn image_caption(app: &App) -> Option<String> {
    app.image.as_ref().map(|image| {
        format!(
            " Viewing {}  ({}×{})  inspector focus ",
            image.name, image.width, image.height
        )
    })
}

/// How many rows the wrapped caption needs at `width`.
pub fn image_caption_rows(app: &App, width: u16) -> u16 {
    image_caption(app).map_or(0, |text| wrapped_rows(usize::from(width), &text))
}

fn wrapped_rows(width: usize, text: &str) -> u16 {
    if width == 0 {
        return 1;
    }
    let mut rows = 1usize;
    let mut column = 0usize;
    for word in text.split_whitespace() {
        let length = word.chars().count();
        if column == 0 {
            column = length;
        } else if column + 1 + length <= width {
            column += 1 + length;
        } else {
            rows += 1;
            column = length;
        }
        while column > width {
            rows += 1;
            column -= width;
        }
    }
    u16::try_from(rows).unwrap_or(u16::MAX)
}
