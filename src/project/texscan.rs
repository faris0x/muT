// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! A small, comment-aware TeX scanner.
//!
//! It finds the commands that carry file paths and ignores anything inside
//! comments or verbatim-like environments. It is deliberately narrow: only
//! the commands in `TRACKED` are reported.

/// Environments whose bodies are never scanned.
const IGNORED_ENVIRONMENTS: [&str; 5] =
    ["verbatim", "verbatim*", "lstlisting", "minted", "comment"];

/// Commands that carry a path or a package name.
const TRACKED: [&str; 13] = [
    "input",
    "include",
    "subfile",
    "includegraphics",
    "includesvg",
    "bibliography",
    "addbibresource",
    "bibliographystyle",
    "lstinputlisting",
    "verbatiminput",
    "inputminted",
    "usepackage",
    "documentclass",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Control word without the leading backslash.
    pub name: String,
    pub argument: Option<String>,
    /// False for the TeX primitive form `\input file`.
    pub braced: bool,
    /// One-based line of the command.
    pub line: usize,
}

impl Command {
    pub fn takes_path(&self) -> bool {
        !matches!(
            self.name.as_str(),
            "usepackage" | "documentclass" | "bibliographystyle"
        ) || self
            .argument
            .as_deref()
            .is_some_and(|argument| argument.contains('/'))
    }
}

/// Scan `text`, returning the tracked commands in source order.
pub fn scan(text: &str) -> Vec<Command> {
    let bytes = text.as_bytes();
    let mut commands = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if !escaped(bytes, i) => {
                i = next_line(bytes, i);
            }
            b'\\' => {
                let start = i;
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                if !bytes[i].is_ascii_alphabetic() {
                    // Control symbol such as `\\` or `\%`.
                    i += 1;
                    continue;
                }
                let name_start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'@') {
                    i += 1;
                }
                let name = &text[name_start..i];
                let line = line_of(text, start);
                if name == "begin" {
                    if let Some((environment, end)) = group_after(text, i) {
                        if IGNORED_ENVIRONMENTS.contains(&environment.trim()) {
                            i = skip_environment(text, end, environment.trim());
                        } else {
                            i = end;
                        }
                    }
                    continue;
                }
                if name == "end" {
                    i = group_after(text, i).map_or(i, |(_, end)| end);
                    continue;
                }
                let Some(name) = TRACKED.iter().find(|tracked| **tracked == name) else {
                    continue;
                };
                let (argument, braced, end) = if *name == "inputminted" {
                    // `\inputminted{language}{file}`: the second group is the file.
                    let (_, after) = group_after(text, i).map_or((String::new(), i), |group| group);
                    let (file, after_file) =
                        group_after(text, after).map_or((String::new(), after), |group| group);
                    (Some(file), true, after_file)
                } else {
                    argument_after(text, i)
                };
                i = end;
                let argument = argument.filter(|argument| !argument.trim().is_empty());
                if argument.is_some() || *name == "documentclass" || *name == "usepackage" {
                    commands.push(Command {
                        name: (*name).to_string(),
                        argument,
                        braced,
                        line,
                    });
                }
            }
            _ => i += 1,
        }
    }
    commands
}

/// Read the next braced group after optional whitespace and optional
/// `[...]` arguments. Falls back to the brace-less TeX primitive for
/// `\input` and `\include`.
fn argument_after(text: &str, mut i: usize) -> (Option<String>, bool, usize) {
    let bytes = text.as_bytes();
    i = skip_space(bytes, i);
    // Optional star, as in `\includegraphics*`.
    if i < bytes.len() && bytes[i] == b'*' {
        i += 1;
        i = skip_space(bytes, i);
    }
    while i < bytes.len() && bytes[i] == b'[' {
        let Some((_, end)) = bracket_group(text, i) else {
            break;
        };
        i = skip_space(bytes, end);
    }
    if i < bytes.len() && bytes[i] == b'{' {
        if let Some((argument, end)) = group_at(text, i) {
            return (Some(argument), true, end);
        }
    }
    // Brace-less form: read a token up to whitespace or a delimiter.
    let start = i;
    while i < bytes.len()
        && !bytes[i].is_ascii_whitespace()
        && !matches!(bytes[i], b'%' | b'\\' | b'{' | b'}')
    {
        i += 1;
    }
    if i > start {
        (Some(text[start..i].to_string()), false, i)
    } else {
        (None, false, i)
    }
}

fn group_after(text: &str, i: usize) -> Option<(String, usize)> {
    let i = skip_space(text.as_bytes(), i);
    group_at(text, i)
}

fn group_at(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'%' if !escaped(bytes, i) => {
                i = next_line(bytes, i);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[start + 1..i].to_string(), i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn bracket_group(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'%' if !escaped(bytes, i) => i = next_line(bytes, i),
            b']' => return Some((text[start + 1..i].to_string(), i + 1)),
            _ => i += 1,
        }
    }
    None
}

/// Skip from just after `\begin{env}` to just after `\end{env}`.
fn skip_environment(text: &str, from: usize, environment: &str) -> usize {
    let needle = format!("\\end{{{environment}}}");
    text[from..]
        .find(&needle)
        .map_or(text.len(), |offset| from + offset + needle.len())
}

fn skip_space(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len()
        && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n' || bytes[i] == b'\r')
    {
        i += 1;
    }
    i
}

fn next_line(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |offset| from + offset + 1)
}

fn escaped(bytes: &[u8], i: usize) -> bool {
    let mut backslashes = 0;
    let mut j = i;
    while j > 0 && bytes[j - 1] == b'\\' {
        backslashes += 1;
        j -= 1;
    }
    backslashes % 2 == 1
}

#[allow(clippy::naive_bytecount)]
fn line_of(text: &str, index: usize) -> usize {
    text.as_bytes()[..index]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count()
        + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        scan(text).into_iter().map(|command| command.name).collect()
    }

    #[test]
    fn finds_inputs_and_graphics() {
        let text =
            "\\input{sections/01-introduction}\n\\includegraphics[width=2cm]{figures/plot}\n";
        let commands = scan(text);
        assert_eq!(commands.len(), 2);
        assert_eq!(
            commands[0].argument.as_deref(),
            Some("sections/01-introduction")
        );
        assert_eq!(commands[1].argument.as_deref(), Some("figures/plot"));
        assert!(commands[0].braced);
    }

    #[test]
    fn ignores_comments_and_escaped_percent() {
        let text = "% \\input{sections/commented}\n\\input{sections/real} % \\input{sections/also-commented}\n";
        assert_eq!(names(text), vec!["input"]);
        let escaped = "50\\% \\input{sections/real}\n";
        assert_eq!(names(escaped), vec!["input"]);
    }

    #[test]
    fn ignores_verbatim_blocks() {
        let text = "\\begin{verbatim}\n\\input{sections/hidden}\n\\end{verbatim}\n\\input{sections/shown}\n";
        let commands = scan(text);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].argument.as_deref(), Some("sections/shown"));
    }

    #[test]
    fn ignores_lstlisting_and_minted() {
        let text = "\\begin{lstlisting}[language=Rust]\n\\input{x}\n\\end{lstlisting}\n\\begin{minted}{python}\n\\input{y}\n\\end{minted}\n\\input{sections/kept}\n";
        let commands = scan(text);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].argument.as_deref(), Some("sections/kept"));
    }

    #[test]
    fn ignores_the_comment_environment() {
        let text = "\\begin{comment}\n\\includegraphics{figures/nope}\n\\end{comment}\n";
        assert!(scan(text).is_empty());
    }

    #[test]
    fn reads_inputminted_second_argument() {
        let text = "\\inputminted{python}{scripts/plot-py}\n";
        let commands = scan(text);
        assert_eq!(commands[0].argument.as_deref(), Some("scripts/plot-py"));
    }

    #[test]
    fn reads_optional_stars_and_brackets() {
        let text = "\\includegraphics*[scale=0.5]{figures/plot}\n";
        assert_eq!(scan(text)[0].argument.as_deref(), Some("figures/plot"));
    }

    #[test]
    fn reads_brace_less_input() {
        let text = "\\input sections/thing\n";
        let commands = scan(text);
        assert_eq!(commands[0].argument.as_deref(), Some("sections/thing"));
        assert!(!commands[0].braced);
    }

    #[test]
    fn reports_line_numbers() {
        let text = "line\nline\n\\input{sections/a}\n";
        assert_eq!(scan(text)[0].line, 3);
    }

    #[test]
    fn keeps_packages_without_slashes() {
        let commands = scan("\\usepackage{amsmath}\n\\usepackage{sty/notes}\n");
        assert_eq!(commands.len(), 2);
        assert!(!commands[0].takes_path());
        assert!(commands[1].takes_path());
    }

    #[test]
    fn multiline_arguments_are_one_command() {
        let text = "\\includegraphics[width=2cm,\nheight=3cm]{figures/plot}\n";
        assert_eq!(scan(text)[0].argument.as_deref(), Some("figures/plot"));
    }
}
