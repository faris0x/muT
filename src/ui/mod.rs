// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Rendering: regions, theme and the editor shell.

pub mod editor;
pub mod status;
pub mod theme;

use ratatui::layout::{Constraint, Layout};
use ratatui::Frame;

use crate::app::App;

pub fn render(app: &App, frame: &mut Frame) {
    let theme = theme::frost();
    let area = frame.area();

    let [editor_area, status_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

    editor::render(app, frame, editor_area, &theme);
    status::render(app, frame, status_area, &theme);
}
