// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The editor: gutter, wrapped text rows and the cursor.

use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, TAB_WIDTH};
use crate::doc::text;
use crate::ui::theme::Theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let gutter = app.gutter_width();
    let rows = usize::from(area.height);
    let mut lines: Vec<Line> = Vec::with_capacity(rows);
    let mut last_line = usize::MAX;
    let mut line_text = String::new();
    let number_width = usize::from(gutter.saturating_sub(1));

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
        let content = text::expand_tabs(
            &text::slice_chars(&line_text, span.start, span.end),
            TAB_WIDTH,
        );

        let is_cursor_line = line == app.cursor.line;
        let background = if is_cursor_line {
            theme.cursor_line_bg
        } else {
            Color::Reset
        };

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

        lines.push(Line::from(vec![
            Span::styled(number, number_style),
            Span::styled(content, Style::default().fg(theme.fg).bg(background)),
        ]));
    }

    if lines.is_empty() {
        lines.push(Line::from(""));
    }

    frame.render_widget(Paragraph::new(lines), area);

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
