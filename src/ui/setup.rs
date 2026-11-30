// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The project setup card, shown once per session when Git is not ready.

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use crate::app::{SetupCard, SetupStep};
use crate::git::GitState;
use crate::ui::card;
use crate::ui::theme::Theme;

pub fn render(frame: &mut Frame, area: Rect, setup: &SetupCard, theme: &Theme) {
    let rect = card::centred(area, 64, 11);
    let inner = card::frame(
        frame,
        rect,
        Line::from(Span::styled(
            " Project setup ",
            Style::default().fg(theme.accent).bold(),
        )),
        theme,
    );
    let lines = content(setup, theme);
    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(theme.bg))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

fn content(setup: &SetupCard, theme: &Theme) -> Vec<Line<'static>> {
    let key = |text: &'static str| Span::styled(text, Style::default().fg(theme.accent).bold());
    let dim = |text: &'static str| Span::styled(text, Style::default().fg(theme.dim));
    let body = |text: String| Span::styled(text, Style::default().fg(theme.fg));
    match &setup.step {
        SetupStep::Offer => {
            let mut lines = match &setup.git {
                GitState::NoRepository => vec![
                    Line::from(body("This project is not a Git repository.".to_string())),
                    Line::from(body(
                        "`mut check` needs one. Editing, building and preview work either way."
                            .to_string(),
                    )),
                    Line::from(""),
                    Line::from(vec![
                        key(" c "),
                        dim("create repository    "),
                        key(" esc "),
                        dim("continue without"),
                    ]),
                ],
                GitState::ParentRepository(parent) => vec![
                    Line::from(body(format!(
                        "A repository exists above this project at {}.",
                        parent.display()
                    ))),
                    Line::from(body(
                        "A project must be its own repository for `mut check` to pass.".to_string(),
                    )),
                    Line::from(""),
                    Line::from(vec![
                        key(" c "),
                        dim("create repository here    "),
                        key(" esc "),
                        dim("continue without"),
                    ]),
                ],
                GitState::Missing => vec![
                    Line::from(body("git is not installed.".to_string())),
                    Line::from(body(
                        "Editing, building and preview still work. `mut check` needs Git."
                            .to_string(),
                    )),
                    Line::from(body("Get it at https://git-scm.com/downloads".to_string())),
                    Line::from(""),
                    Line::from(vec![key(" esc "), dim("continue without")]),
                ],
                GitState::Ready => Vec::new(),
            };
            if lines.is_empty() {
                lines.push(Line::from(body("Git is ready.".to_string())));
            }
            lines
        }
        SetupStep::Name => vec![
            Line::from(body("Git needs a name for the first commit.".to_string())),
            Line::from(""),
            Line::from(vec![dim("name: "), body(setup.name.clone())]),
            Line::from(""),
            Line::from(vec![
                key(" enter "),
                dim("continue    "),
                key(" esc "),
                dim("cancel"),
            ]),
        ],
        SetupStep::Email => vec![
            Line::from(body("And an email address.".to_string())),
            Line::from(""),
            Line::from(vec![dim("email: "), body(setup.email.clone())]),
            Line::from(""),
            Line::from(vec![
                key(" enter "),
                dim("create repository    "),
                key(" esc "),
                dim("cancel"),
            ]),
        ],
        SetupStep::Busy => vec![
            Line::from(body("Creating the repository...".to_string())),
            Line::from(""),
            Line::from(dim("The project files are kept as they are.")),
        ],
        SetupStep::Error(message) => vec![
            Line::from(Span::styled(
                message.clone(),
                Style::default().fg(theme.err),
            )),
            Line::from(""),
            Line::from(vec![key(" esc "), dim("dismiss")]),
        ],
    }
}
