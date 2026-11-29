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
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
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
static KEYBOARD_ENHANCED: AtomicBool = AtomicBool::new(false);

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
            let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES;
            if execute!(out, PushKeyboardEnhancementFlags(flags)).is_ok() {
                KEYBOARD_ENHANCED.store(true, Ordering::SeqCst);
            }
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

    if KEYBOARD_ENHANCED.swap(false, Ordering::SeqCst) {
        let _ = execute!(out, PopKeyboardEnhancementFlags);
    }
    let _ = execute!(out, DisableBracketedPaste, DisableMouseCapture);

    if kitty::available() {
        kitty::delete_all(&mut out);
    }

    let _ = execute!(out, LeaveAlternateScreen, cursor::Show);
    let _ = disable_raw_mode();
    let _ = out.flush();
}

/// Alias used by the panic hook, where the terminal must be restored before
/// the report is printed.
pub fn restore_now() {
    restore();
}
