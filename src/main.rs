// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use color_eyre::Result;
use r#mut::{app::App, cli, logging, run, term};

fn main() -> Result<()> {
    color_eyre::install()?;
    logging::init()?;
    install_panic_hook();
    term::signals::install()?;

    let command = match cli::parse_env() {
        Ok(command) => command,
        Err(error) => {
            eprintln!("mut: {error}");
            eprintln!("Try `mut --help`.");
            std::process::exit(2);
        }
    };

    match command {
        cli::Command::Help => {
            cli::print_help();
            Ok(())
        }
        cli::Command::Version => {
            println!("μT {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        cli::Command::SelftestPanic => selftest_panic(),
        cli::Command::Open { target } => App::new(target).run(),
        cli::Command::Check { path } => {
            std::process::exit(run::check(path));
        }
        cli::Command::Build { entrypoint } => match run::build(entrypoint) {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!("mut build: {error}");
                std::process::exit(1);
            }
        },
        cli::Command::Init {
            path,
            no_git,
            name,
            email,
        } => match run::init(path, no_git, name.as_deref(), email.as_deref()) {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!("mut init: {error}");
                std::process::exit(1);
            }
        },
    }
}

/// Enter the terminal, draw one frame, then panic on purpose. The check script
/// uses this to prove that the panic hook restores the screen.
fn selftest_panic() -> Result<()> {
    let (_guard, mut tui) = term::TerminalGuard::enter()?;
    let app = App::new(None);
    tui.draw(|frame| r#mut::ui::render(&app, frame))?;
    panic!("deliberate panic for the terminal restore check");
}

/// Restore the terminal before the error report is printed. The previous hook
/// is the one colour-eyre installed, so the backtrace still renders normally.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        r#mut::fs::recovery::flush_remembered();
        term::restore_now();
        previous(info);
    }));
}
