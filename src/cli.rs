// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Command line parsing.
//!
//! `mut` with no subcommand opens the editor. The subcommands are reserved
//! words, so a directory called `check` is opened with `mut ./check`.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Open {
        target: Option<PathBuf>,
    },
    Check {
        path: Option<PathBuf>,
    },
    Build {
        entrypoint: Option<String>,
    },
    Init {
        path: Option<PathBuf>,
        no_git: bool,
        name: Option<String>,
        email: Option<String>,
    },
    Help,
    Version,
    SelftestPanic,
}

pub fn parse_env() -> Result<Command, String> {
    parse(std::env::args().skip(1))
}

pub fn parse<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();

    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Command::Help);
    }
    if args.iter().any(|arg| arg == "-v" || arg == "--version") {
        return Ok(Command::Version);
    }
    if args.iter().any(|arg| arg == "--selftest-panic") {
        return Ok(Command::SelftestPanic);
    }

    match args.first().map(String::as_str) {
        None => Ok(Command::Open { target: None }),
        Some("check") => parse_check(&args[1..]),
        Some("build") => parse_build(&args[1..]),
        Some("init") => parse_init(&args[1..]),
        Some(other) if other.starts_with('-') && other != "-" => {
            Err(format!("unknown option {other}"))
        }
        Some(other) => {
            if args.len() > 1 {
                return Err(format!("unexpected argument {}", args[1]));
            }
            Ok(Command::Open {
                target: Some(PathBuf::from(other)),
            })
        }
    }
}

fn parse_check(args: &[String]) -> Result<Command, String> {
    let path = match args {
        [] => None,
        [one] => {
            if one.starts_with('-') {
                return Err(format!("unknown option {one}"));
            }
            Some(PathBuf::from(one))
        }
        [_, extra, ..] => return Err(format!("unexpected argument {extra}")),
    };
    Ok(Command::Check { path })
}

fn parse_build(args: &[String]) -> Result<Command, String> {
    let entrypoint = match args {
        [] => None,
        [one] => {
            if one.starts_with('-') {
                return Err(format!("unknown option {one}"));
            }
            Some(one.clone())
        }
        [_, extra, ..] => return Err(format!("unexpected argument {extra}")),
    };
    Ok(Command::Build { entrypoint })
}

fn parse_init(args: &[String]) -> Result<Command, String> {
    let mut path = None;
    let mut no_git = false;
    let mut name = None;
    let mut email = None;
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        match argument.as_str() {
            "--no-git" => no_git = true,
            "--name" | "--email" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("{argument} needs a value"));
                };
                if argument == "--name" {
                    name = Some(value.clone());
                } else {
                    email = Some(value.clone());
                }
                index += 1;
            }
            other if other.starts_with("--name=") => {
                name = Some(other["--name=".len()..].to_string());
            }
            other if other.starts_with("--email=") => {
                email = Some(other["--email=".len()..].to_string());
            }
            other if other.starts_with('-') => return Err(format!("unknown option {other}")),
            other => {
                if path.is_some() {
                    return Err(format!("unexpected argument {other}"));
                }
                path = Some(PathBuf::from(other));
            }
        }
        index += 1;
    }
    Ok(Command::Init {
        path,
        no_git,
        name,
        email,
    })
}

pub fn print_help() {
    println!("Usage: mut [path]");
    println!("       mut check [path]");
    println!("       mut build [entrypoint]");
    println!("       mut init [path] [--no-git] [--name NAME] [--email EMAIL]");
    println!();
    println!("A terminal LaTeX studio.");
    println!();
    println!("Commands:");
    println!("  (none)          open the editor in the current directory");
    println!("  path            open the editor at a file or project directory");
    println!("  check [path]    validate the project layout; needs Git");
    println!("  build [entry]   build an entrypoint into build/<stem>.pdf");
    println!("  init [path]     scaffold a project and make the first commit");
    println!();
    println!("Options:");
    println!("  -h, --help      show this help");
    println!("  -v, --version   show the version");
    println!("      --no-git    do not create a repository (init only)");
    println!("      --name      Git user.name for the initial commit (init only)");
    println!("      --email     Git user.email for the initial commit (init only)");
    println!();
    println!("Diagnostics:");
    println!("  --selftest-panic   enter the terminal and panic, to check restore");
    println!();
    println!("Logs: {}", crate::config::paths::log_file().display());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|arg| (*arg).to_string()))
    }

    #[test]
    fn no_arguments_opens_the_editor() {
        assert_eq!(parse_args(&[]), Ok(Command::Open { target: None }));
    }

    #[test]
    fn a_path_opens_the_editor() {
        assert_eq!(
            parse_args(&["paper"]),
            Ok(Command::Open {
                target: Some(PathBuf::from("paper"))
            })
        );
    }

    #[test]
    fn subcommands_win_over_paths() {
        assert_eq!(parse_args(&["check"]), Ok(Command::Check { path: None }));
        assert_eq!(
            parse_args(&["check", "paper"]),
            Ok(Command::Check {
                path: Some(PathBuf::from("paper"))
            })
        );
    }

    #[test]
    fn build_takes_an_entrypoint_name() {
        assert_eq!(
            parse_args(&["build", "cover-letter.tex"]),
            Ok(Command::Build {
                entrypoint: Some("cover-letter.tex".to_string())
            })
        );
    }

    #[test]
    fn init_takes_flags() {
        assert_eq!(
            parse_args(&["init", "paper", "--no-git", "--name", "A", "--email", "a@b"]),
            Ok(Command::Init {
                path: Some(PathBuf::from("paper")),
                no_git: true,
                name: Some("A".to_string()),
                email: Some("a@b".to_string()),
            })
        );
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(parse_args(&["build", "--help"]), Ok(Command::Help));
        assert_eq!(parse_args(&["check", "-v"]), Ok(Command::Version));
    }

    #[test]
    fn unknown_options_are_errors() {
        assert!(parse_args(&["--nope"]).is_err());
        assert!(parse_args(&["check", "--nope"]).is_err());
    }
}
