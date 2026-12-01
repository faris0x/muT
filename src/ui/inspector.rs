// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The inspector: problems, the build log, files, outline and git.

use std::fmt::Write as _;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use crate::app::{App, Focus, InspectorTab};
use crate::doc::bidi;
use crate::tex::Severity;
use crate::ui::theme::Theme;

/// The narrowest inspector that still shows every tab label.
pub fn minimum_tab_width(app: &App) -> u16 {
    let width = |compact: bool| {
        let problems = match app.problems.len() {
            0 => (if compact { " Prob " } else { " Problems " }).to_string(),
            count => {
                if compact {
                    format!(" Prob {count} ")
                } else {
                    format!(" Problems {count} ")
                }
            }
        };
        let preview = if app.preview.pages == 0 {
            (if compact { " Prev " } else { " Preview " }).to_string()
        } else if compact {
            format!(" Prev {}/{} ", app.preview.page + 1, app.preview.pages)
        } else {
            format!(" Preview {}/{} ", app.preview.page + 1, app.preview.pages)
        };
        let outline = if compact { " Outl " } else { " Outline " };
        [
            problems.as_str(),
            " Log ",
            preview.as_str(),
            " Files ",
            outline,
            " Git ",
        ]
        .iter()
        .map(|label| label.chars().count())
        .sum::<usize>()
            + 5
            + 2
    };
    let compact = width(true);
    let full = width(false);
    let min = if full >= 56 { full } else { compact };
    u16::try_from(min).unwrap_or(u16::MAX)
}

/// Key groups for the inspector footer. Each group is kept whole when the
/// footer wraps.
pub fn hint_groups(app: &App) -> Vec<&'static str> {
    match app.inspector.tab {
        InspectorTab::Problems | InspectorTab::Outline => {
            vec!["↑/↓ select", "Enter jump", "Esc editor"]
        }
        InspectorTab::Log => vec!["↑/↓ scroll", "Esc editor"],
        InspectorTab::Preview => vec![
            "+/- zoom",
            "PgUp/PgDn page",
            "←↑↓→ pan",
            "Shift+←/→ split",
            "i invert",
            "Esc",
        ],
        InspectorTab::Files => vec![
            "Enter open",
            "n new",
            "N folder",
            "F2 rename",
            "Del delete",
            "d copy",
            "r root",
            "f filter",
            "Esc editor",
        ],
        InspectorTab::Git => vec![
            "Enter diff",
            "s stage",
            "u unstage",
            "c commit",
            "l log",
            "b blame",
            "r refresh",
            "Esc",
        ],
    }
}

/// Pack whole groups into lines no wider than `width`.
pub fn wrapped_groups(groups: &[&str], width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for group in groups {
        let length = group.chars().count();
        if current.is_empty() {
            current = (*group).to_string();
        } else if current.chars().count() + 2 + length <= width {
            current.push_str("  ");
            current.push_str(group);
        } else {
            lines.push(current);
            current = (*group).to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub fn footer_height(app: &App, width: u16) -> u16 {
    let lines = wrapped_groups(&hint_groups(app), usize::from(width.max(1)));
    u16::try_from(lines.len()).unwrap_or(1).max(1)
}

pub fn render(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let focused = app.focus == Focus::Inspector;
    let border = if focused { theme.accent } else { theme.border };

    let compact = area.width < 56;
    let problems = match app.problems.len() {
        0 => (if compact { " Prob " } else { " Problems " }).to_string(),
        count => {
            if compact {
                format!(" Prob {count} ")
            } else {
                format!(" Problems {count} ")
            }
        }
    };
    let preview = if app.preview.pages == 0 {
        (if compact { " Prev " } else { " Preview " }).to_string()
    } else if compact {
        format!(" Prev {}/{} ", app.preview.page + 1, app.preview.pages)
    } else {
        format!(" Preview {}/{} ", app.preview.page + 1, app.preview.pages)
    };
    let outline = if compact { " Outl " } else { " Outline " };
    let mut title = Vec::new();
    for (index, (label, tab)) in [
        (problems.as_str(), InspectorTab::Problems),
        (" Log ", InspectorTab::Log),
        (preview.as_str(), InspectorTab::Preview),
        (" Files ", InspectorTab::Files),
        (outline, InspectorTab::Outline),
        (" Git ", InspectorTab::Git),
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

    let footer_lines = wrapped_groups(&hint_groups(app), usize::from(inner.width.max(1)));
    let footer_height = u16::try_from(footer_lines.len()).unwrap_or(1).max(1);
    let [content_area, footer_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(footer_height)]).areas(inner);

    match app.inspector.tab {
        InspectorTab::Problems => render_problems(app, frame, content_area, theme),
        InspectorTab::Log => render_log(app, frame, content_area, theme),
        InspectorTab::Preview => render_preview(app, frame, content_area, theme),
        InspectorTab::Files => render_files(app, frame, content_area, theme),
        InspectorTab::Outline => render_outline(app, frame, content_area, theme),
        InspectorTab::Git => render_git(app, frame, content_area, theme),
    }

    let lines: Vec<Line> = footer_lines
        .into_iter()
        .map(|line| {
            Line::from(Span::styled(
                line,
                Style::default().fg(theme.dim).bg(theme.bg),
            ))
        })
        .collect();
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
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

    let width = usize::from(area.width);
    let visible = usize::from(area.height);
    let mut blocks: Vec<(usize, Vec<Line>)> = Vec::with_capacity(app.problems.len());
    let mut selected_start = 0;
    let mut selected_len = 1;
    for (index, problem) in app.problems.iter().enumerate() {
        let selected = index == app.inspector.selected;
        if selected {
            selected_start = blocks.iter().map(|(_, lines)| lines.len()).sum();
        }
        let background = if selected && app.focus == Focus::Inspector {
            theme.selection_bg
        } else {
            theme.bg
        };
        let colour = match problem.severity {
            Severity::Error => theme.err,
            Severity::Warning => theme.warn,
        };
        let prefix = format!(" {:>5} ", problem.line + 1);
        let label = problem
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let message = problem.message.lines().next().unwrap_or_default();
        let text = if label.is_empty() {
            message.to_string()
        } else {
            format!("{label}: {message}")
        };
        let text = bidi::display_text(&text);
        let wrapped = wrap_text(&text, width.saturating_sub(prefix.chars().count()).max(1));
        let block_len = wrapped.len().max(1);
        let mut lines = Vec::with_capacity(block_len);
        for (line_index, part) in wrapped.into_iter().enumerate() {
            let mut text = if line_index == 0 {
                format!("{prefix}{part}")
            } else {
                format!("{}{part}", " ".repeat(prefix.chars().count()))
            };
            let length = text.chars().count();
            if length > width {
                text = text.chars().take(width).collect();
            } else if length < width {
                text.push_str(&" ".repeat(width - length));
            }
            lines.push(Line::from(Span::styled(
                text,
                Style::default().fg(colour).bg(background),
            )));
        }
        if selected {
            selected_len = block_len;
        }
        blocks.push((block_len, lines));
    }

    let total: usize = blocks.iter().map(|(length, _)| *length).sum();
    let offset = selected_start
        .saturating_sub(visible.saturating_sub(selected_len.max(1)) / 2)
        .min(total.saturating_sub(visible));
    let lines: Vec<Line> = blocks
        .into_iter()
        .flat_map(|(_, lines)| lines)
        .skip(offset)
        .take(visible)
        .collect();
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
    let width = usize::from(area.width).saturating_sub(1).max(1);
    let mut lines: Vec<Line> = Vec::new();
    for line in &app.build_log {
        let colour = if line.starts_with('!') {
            theme.err
        } else if line.contains("Warning") {
            theme.warn
        } else {
            theme.dim
        };
        let line = bidi::display_text(line);
        for part in wrap_text(&line, width) {
            let mut text = format!(" {part}");
            let length = text.chars().count();
            if length > width + 1 {
                text = text.chars().take(width + 1).collect();
            }
            lines.push(Line::from(Span::styled(
                text,
                Style::default().fg(colour).bg(theme.bg),
            )));
        }
    }
    let total = lines.len();
    let end = total.saturating_sub(app.inspector.log_scroll).min(total);
    let start = end.saturating_sub(visible);
    let shown = lines
        .into_iter()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(shown).style(Style::default().bg(theme.bg)),
        area,
    );
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        if current.is_empty() {
            if word_len <= width {
                current.push_str(word);
            } else {
                let chars: Vec<char> = word.chars().collect();
                for chunk in chars.chunks(width) {
                    lines.push(chunk.iter().collect());
                }
            }
            continue;
        }
        if current.chars().count() + 1 + word_len <= width {
            current.push(' ');
            current.push_str(word);
            continue;
        }
        lines.push(std::mem::take(&mut current));
        if word_len <= width {
            current.push_str(word);
        } else {
            let chars: Vec<char> = word.chars().collect();
            for chunk in chars.chunks(width) {
                lines.push(chunk.iter().collect());
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn render_files(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let entries = app.workspace.entries();
    if entries.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No files",
                Style::default().fg(theme.dim).bg(theme.bg),
            )))
            .style(Style::default().bg(theme.bg)),
            area,
        );
        return;
    }

    let visible = usize::from(area.height);
    let selected = app.workspace.selected;
    let offset = selected.saturating_sub(visible.saturating_sub(1));
    let width = usize::from(area.width);
    let active = app.buffer.path();
    let mut lines = Vec::with_capacity(visible);

    for (index, entry) in entries.iter().enumerate().skip(offset).take(visible) {
        let is_selected = index == selected && app.focus == Focus::Inspector;
        let background = if is_selected {
            theme.selection_bg
        } else {
            theme.bg
        };
        let name = entry
            .path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let indent = "  ".repeat(entry.depth);
        let marker = if entry.is_dir {
            if app
                .workspace
                .expanded()
                .any(|directory| directory == &entry.path)
            {
                "v "
            } else {
                "> "
            }
        } else if active == Some(entry.path.as_path()) {
            "* "
        } else {
            "  "
        };
        let root = if entry.is_root_file { " [root]" } else { "" };
        let git = if entry.is_dir {
            "  ".to_string()
        } else {
            app.git_status
                .as_ref()
                .and_then(|status| status.files.iter().find(|file| file.path == entry.path))
                .map_or_else(|| "  ".to_string(), |file| format!("{} ", file.marker()))
        };
        let text = format!(" {indent}{marker}{git}{name}{root}");
        let text: String = text.chars().take(width).collect();
        let colour = if entry.is_dir {
            theme.dim
        } else if active == Some(entry.path.as_path()) {
            theme.accent
        } else {
            theme.fg
        };
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(colour).bg(background),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        area,
    );
}

fn render_outline(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    if app.outline.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No headings yet",
                Style::default().fg(theme.dim).bg(theme.bg),
            )))
            .style(Style::default().bg(theme.bg)),
            area,
        );
        return;
    }

    let visible = usize::from(area.height);
    let selected = app.inspector.outline_selected;
    let offset = selected.saturating_sub(visible.saturating_sub(1));
    let width = usize::from(area.width);
    let mut lines = Vec::with_capacity(visible);

    for (index, item) in app.outline.iter().enumerate().skip(offset).take(visible) {
        let is_selected = index == selected && app.focus == Focus::Inspector;
        let background = if is_selected {
            theme.selection_bg
        } else {
            theme.bg
        };
        let indent = "  ".repeat(item.level.min(6));
        let title = bidi::display_text(&item.title);
        let text = format!(" {indent}{title}");
        let text: String = text.chars().take(width).collect();
        let colour = if is_selected {
            theme.accent
        } else if item.level <= 2 {
            theme.fg
        } else {
            theme.dim
        };
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(colour).bg(background),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        area,
    );
}

fn render_git(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let Some(status) = &app.git_status else {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No repository for this project",
                Style::default().fg(theme.dim).bg(theme.bg),
            )))
            .style(Style::default().bg(theme.bg)),
            area,
        );
        return;
    };

    let [header_area, list_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(area);
    let mut head = format!(" {} ", status.branch);
    if status.ahead > 0 {
        let _ = write!(head, "+{} ", status.ahead);
    }
    if status.behind > 0 {
        let _ = write!(head, "-{} ", status.behind);
    }
    if status.files.is_empty() {
        head.push_str(" clean");
    } else {
        let staged = status
            .files
            .iter()
            .filter(|file| file.index != '.' && file.index != '?')
            .count();
        let worktree = status
            .files
            .iter()
            .filter(|file| file.worktree != '.' && file.worktree != '?')
            .count();
        let _ = write!(head, " {staged} staged  {worktree} worktree");
    }
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            head,
            Style::default().fg(theme.dim).bg(theme.bg),
        )))
        .style(Style::default().bg(theme.bg)),
        header_area,
    );

    let visible = usize::from(list_area.height);
    let selected = app.inspector.git_selected;
    let offset = selected.saturating_sub(visible.saturating_sub(1));
    let width = usize::from(list_area.width);
    let mut lines = Vec::with_capacity(visible);
    let root = &status.repo;
    for (index, file) in status.files.iter().enumerate().skip(offset).take(visible) {
        let is_selected = index == selected && app.focus == Focus::Inspector;
        let background = if is_selected {
            theme.selection_bg
        } else {
            theme.bg
        };
        let code = format!("{}{}", file.index, file.worktree);
        let colour = if file.worktree != '.' {
            theme.warn
        } else if file.index != '.' {
            theme.ok
        } else {
            theme.dim
        };
        let relative = file.path.strip_prefix(root).unwrap_or(&file.path);
        let text = format!(" {code} {}", relative.display());
        let text: String = text.chars().take(width).collect();
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(colour).bg(background),
        )));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            " Clean working tree",
            Style::default().fg(theme.dim).bg(theme.bg),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme.bg)),
        list_area,
    );
}

fn render_preview(app: &App, frame: &mut Frame, area: Rect, theme: &Theme) {
    let message = if app.preview.pdf.is_none() {
        "No preview yet. Build with Ctrl+B."
    } else if let Some(error) = &app.preview.error {
        error.as_str()
    } else if app.preview_hidden {
        "Resizing…"
    } else if app.preview.image.is_none() {
        "Rendering…"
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
        .alignment(ratatui::layout::Alignment::Center)
        .style(Style::default().bg(theme.bg)),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_wrap_to_the_width() {
        let wrapped = wrap_text("a very long line that must wrap several times over", 12);
        assert!(wrapped.len() > 1);
        for line in wrapped {
            assert!(line.chars().count() <= 12, "{line}");
        }
    }

    #[test]
    fn hint_groups_wrap_without_splitting_a_group() {
        let groups = [
            "+/- zoom",
            "PgUp/PgDn page",
            "←↑↓→ pan",
            "Shift+←/→ split",
            "i invert",
            "Esc",
        ];
        let lines = wrapped_groups(&groups, 24);
        assert!(lines.len() > 1);
        for line in &lines {
            assert!(line.chars().count() <= 24, "{line}");
            for part in line.split("  ") {
                assert!(groups.contains(&part), "split group {part}");
            }
        }
    }
}
