// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Terminal lifecycle: alternate screen, raw mode, keyboard protocol and the
//! Kitty graphics channel. Every path out of the program, including a panic or
//! a signal, must pass through [`restore`].

pub mod kitty;
pub mod signals;

use std::io::{stdout, Stdout, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};

use color_eyre::Result;
use crossterm::cursor;
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};

pub type Tui = Terminal<CrosstermBackend<Stdout>>;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CELL_SIZE: std::sync::OnceLock<(u16, u16)> = std::sync::OnceLock::new();

/// Owns the terminal for the lifetime of the app. Dropping it restores
/// everything that was changed on entry.
pub struct TerminalGuard;

impl TerminalGuard {
    pub fn enter() -> Result<(Self, Tui)> {
        enable_raw_mode()?;
        ACTIVE.store(true, Ordering::SeqCst);
        let guard = Self;

        let mut out = stdout();
        execute!(
            out,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            cursor::Hide
        )?;

        if kitty::available() {
            query_cell_size(&mut out);
        }

        // Some environments report no size at all, for example a bare pty.
        // A fixed viewport keeps the app usable instead of failing at startup.
        let tui = match crossterm::terminal::size() {
            Ok((width, height)) if width > 0 && height > 0 => {
                Terminal::new(CrosstermBackend::new(out))?
            }
            _ => {
                tracing::warn!("terminal size unavailable, using a fixed 80x24 viewport");
                Terminal::with_options(
                    CrosstermBackend::new(out),
                    TerminalOptions {
                        viewport: Viewport::Fixed(Rect::new(0, 0, 80, 24)),
                    },
                )?
            }
        };
        // Entering the alternate screen clears it, and the first draw paints
        // every cell. Calling Terminal::clear here would query the terminal
        // for the cursor position, which hangs on an unresponsive pty.
        Ok((guard, tui))
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore();
    }
}

/// Undo every terminal change, exactly once. Safe to call from a panic hook
/// and from a signal thread.
pub fn restore() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }

    let mut out = stdout();

    let _ = execute!(out, DisableBracketedPaste, DisableMouseCapture);

    if kitty::available() {
        kitty::delete_all(&mut out);
    }

    let _ = execute!(out, LeaveAlternateScreen, cursor::Show);
    let _ = disable_raw_mode();
    let _ = out.flush();
}

/// The terminal cell in pixels, when the terminal reported it. Falls back to
/// a common monospace cell.
pub fn cell_size() -> (u16, u16) {
    *CELL_SIZE.get().unwrap_or(&(8, 16))
}

/// Ask Kitty for the cell size in pixels (`CSI 16 t`). The reply is read
/// before the event loop starts, so no input is stolen.
fn query_cell_size(out: &mut impl std::io::Write) {
    let _ = out.write_all(b"\x1b[16t");
    let _ = out.flush();

    let stdin = rustix::stdio::stdin();
    let mut fds = [rustix::event::PollFd::new(
        &stdin,
        rustix::event::PollFlags::IN,
    )];
    let timeout = rustix::time::Timespec {
        tv_sec: 0,
        tv_nsec: 200_000_000,
    };
    if rustix::event::poll(&mut fds, Some(&timeout)).unwrap_or(0) == 0 {
        return;
    }

    let mut buffer = [0u8; 64];
    let Ok(read) = rustix::io::read(stdin, &mut buffer) else {
        return;
    };
    let reply = String::from_utf8_lossy(&buffer[..read]);
    let Some(rest) = reply.split("[6;").nth(1) else {
        return;
    };
    let Some(body) = rest.split('t').next() else {
        return;
    };
    let mut parts = body.split(';');
    let (Some(height), Some(width)) = (parts.next(), parts.next()) else {
        return;
    };
    if let (Ok(height), Ok(width)) = (height.parse::<u16>(), width.parse::<u16>()) {
        let _ = CELL_SIZE.set((width, height));
    }
}

/// Alias used by the panic hook, where the terminal must be restored before
/// the report is printed.
pub fn restore_now() {
    restore();
}
