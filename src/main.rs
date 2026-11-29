// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use color_eyre::Result;
use mu_t::{app::App, cli, logging, term};

fn main() -> Result<()> {
    color_eyre::install()?;
    let log_path = logging::init()?;
    install_panic_hook();
    term::signals::install()?;

    let args = cli::parse();
    if args.help {
        cli::print_help();
        return Ok(());
    }
    if args.version {
        println!("muT {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.selftest_panic {
        return selftest_panic();
    }

    let target: Option<PathBuf> = args.target;
    App::new(target, log_path).run()
}

/// Enter the terminal, draw one frame, then panic on purpose. The check script
/// uses this to prove that the panic hook restores the screen.
fn selftest_panic() -> Result<()> {
    let (_guard, mut tui) = term::TerminalGuard::enter()?;
    let app = App::new(None, PathBuf::from("selftest"));
    tui.draw(|frame| mu_t::ui::render(&app, frame))?;
    panic!("deliberate panic for the terminal restore check");
}

/// Restore the terminal before the error report is printed. The previous hook
/// is the one colour-eyre installed, so the backtrace still renders normally.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        term::restore_now();
        previous(info);
    }));
}
