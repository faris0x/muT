// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The editor body: gutter, wrapped text rows, selection and the cursor.

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;
use crate::doc::text;
use crate::ui::theme::Theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let gutter = app.gutter_width();
    let rows = usize::from(area.height);
    let mut lines: Vec<Line> = Vec::with_capacity(rows);
    let mut last_line = usize::MAX;
    let mut line_text = String::new();
    let number_width = usize::from(gutter.saturating_sub(1));
    let selection = app.selection_range();
    let tab_width = app.config.editor.tab_width;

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

        let normal = Style::default().fg(theme.fg).bg(background);
        let selected = Style::default().fg(theme.fg).bg(theme.selection_bg);

        let mut text_spans: Vec<Span> = Vec::new();
        let mut column = 0;

        if let Some((start, end)) = selection_in_row(app, selection, line, span) {
            column = push_piece(
                &mut text_spans,
                &line_text,
                span.start,
                start,
                column,
                normal,
                tab_width,
            );
            column = push_piece(
                &mut text_spans,
                &line_text,
                start,
                end,
                column,
                selected,
                tab_width,
            );
            push_piece(
                &mut text_spans,
                &line_text,
                end,
                span.end,
                column,
                normal,
                tab_width,
            );
        } else {
            push_piece(
                &mut text_spans,
                &line_text,
                span.start,
                span.end,
                0,
                normal,
                tab_width,
            );
        }

        let number = if index == 0 {
            format!("{:>number_width$} ", line + 1)
        } else {
            " ".repeat(usize::from(gutter))
        };
        let number_style = if is_cursor_line {
            Style::default().fg(theme.accent).bg(background)
        } else {
            Style::default().fg(theme.dim).bg(background)
        };

        let mut spans = vec![Span::styled(number, number_style)];
        spans.extend(text_spans);
        lines.push(Line::from(spans));
    }

    if lines.is_empty() {
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        area,
    );

    if app.prompt().is_some() {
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

fn push_piece(
    spans: &mut Vec<Span<'static>>,
    line: &str,
    from: usize,
    to: usize,
    start_col: usize,
    style: Style,
    tab_width: usize,
) -> usize {
    if from >= to {
        return start_col;
    }
    let piece = text::slice_chars(line, from, to);
    let (expanded, next) = text::expand_tabs_from(&piece, tab_width, start_col);
    spans.push(Span::styled(expanded, style));
    next
}
