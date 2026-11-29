// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

pub struct Args {
    pub target: Option<PathBuf>,
    pub help: bool,
    pub version: bool,
    pub selftest_panic: bool,
}

pub fn parse() -> Args {
    let mut target = None;
    let mut help = false;
    let mut version = false;
    let mut selftest_panic = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => help = true,
            "-v" | "--version" => version = true,
            "--selftest-panic" => selftest_panic = true,
            other if other.starts_with('-') && other != "-" => {
                eprintln!("muT: unknown option {other}");
            }
            other => {
                if target.is_none() {
                    target = Some(PathBuf::from(other));
                }
            }
        }
    }

    Args {
        target,
        help,
        version,
        selftest_panic,
    }
}

pub fn print_help() {
    println!("Usage: muT [path]");
    println!();
    println!("A terminal LaTeX studio.");
    println!();
    println!("Arguments:");
    println!("  path            .tex file or workspace directory to open");
    println!();
    println!("Options:");
    println!("  -h, --help      show this help");
    println!("  -v, --version   show the version");
    println!();
    println!("Diagnostics:");
    println!("  --selftest-panic   enter the terminal and panic, to check restore");
    println!();
    println!("Logs: {}", crate::config::paths::log_file().display());
}
