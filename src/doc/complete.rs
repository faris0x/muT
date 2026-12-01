// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Context-aware LaTeX completion.
//!
//! Nothing here completes a bare word. Every item comes from a LaTeX
//! context: a control sequence after `\`, an environment inside `\begin{`,
//! a label, citation, file, package or bibliography style inside the
//! argument that expects it.

use crate::tex::index::CompletionIndex;
use crate::tex::knowledge::{self, Definition};

const MAX_ITEMS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Context {
    Command {
        prefix: String,
        start: usize,
    },
    Environment {
        prefix: String,
        start: usize,
        end: usize,
        closing: bool,
    },
    Package {
        prefix: String,
        start: usize,
        end: usize,
    },
    Label {
        prefix: String,
        start: usize,
        end: usize,
    },
    Citation {
        prefix: String,
        start: usize,
        end: usize,
    },
    File {
        prefix: String,
        start: usize,
        end: usize,
        graphics: bool,
    },
    BibStyle {
        prefix: String,
        start: usize,
        end: usize,
    },
}

impl Context {
    pub fn prefix(&self) -> &str {
        match self {
            Self::Command { prefix, .. }
            | Self::Environment { prefix, .. }
            | Self::Package { prefix, .. }
            | Self::Label { prefix, .. }
            | Self::Citation { prefix, .. }
            | Self::File { prefix, .. }
            | Self::BibStyle { prefix, .. } => prefix,
        }
    }

    /// Character range on the cursor line that an accepted item replaces.
    pub fn range(&self) -> (usize, usize) {
        match self {
            Self::Command { start, .. } => (*start, *start + self.prefix().chars().count() + 1),
            Self::Environment { start, end, .. }
            | Self::Package { start, end, .. }
            | Self::Label { start, end, .. }
            | Self::Citation { start, end, .. }
            | Self::File { start, end, .. }
            | Self::BibStyle { start, end, .. } => (*start, *end),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Command,
    Environment,
    Package,
    Label,
    Citation,
    File,
    BibStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The label in the popup.
    pub label: String,
    /// The complete replacement text for the context range.
    pub insert: String,
    /// The popup's right-hand detail.
    pub detail: String,
    pub kind: ItemKind,
    /// Character offsets inside `insert` where Tab stops.
    pub tab_stops: Vec<usize>,
    /// True for the richer environment skeleton, marked with `*`.
    pub rich: bool,
}

impl Item {
    fn plain(label: String, insert: String, detail: String, kind: ItemKind) -> Self {
        Self {
            label,
            insert,
            detail,
            kind,
            tab_stops: Vec::new(),
            rich: false,
        }
    }

    /// The part of the insertion the user has not typed yet.
    pub fn ghost(&self, typed: &str) -> Option<String> {
        let rest = self.insert.strip_prefix(typed)?;
        let first = rest.split('\n').next().unwrap_or("");
        (!first.is_empty()).then(|| first.to_string())
    }
}

/// Detect what the cursor is completing. `line` is the cursor line and
/// `col` is a character column within it.
pub fn detect(line: &str, col: usize) -> Option<Context> {
    let chars: Vec<char> = line.chars().collect();
    let col = col.min(chars.len());

    // A control sequence being typed wins over any enclosing group.
    if let Some(start) = command_start(&chars, col) {
        return Some(Context::Command {
            prefix: chars[start + 1..col].iter().collect(),
            start,
        });
    }

    let open = innermost_group(&chars, col)?;
    let (start, _end, open_char) = open;
    let command = command_before(&chars, start);
    let command = command?;
    let closing = chars.get(col) == Some(&'}');
    let close = if closing { col + 1 } else { col };

    match command.as_str() {
        "begin" | "end" => {
            if open_char != '{' {
                return None;
            }
            let prefix: String = chars[start + 1..col].iter().collect();
            let prefix = prefix.trim_start().to_string();
            let skipped = chars[start + 1..col]
                .iter()
                .take_while(|ch| ch.is_whitespace())
                .count();
            Some(Context::Environment {
                prefix,
                start: start + 1 + skipped,
                end: if closing { col + 1 } else { col },
                closing: command == "end",
            })
        }
        "usepackage" | "RequirePackage" | "documentclass" | "LoadClass" if open_char == '{' => {
            let (start, prefix) = list_prefix(&chars, start, col);
            Some(Context::Package {
                prefix,
                start,
                end: close,
            })
        }
        "bibliographystyle" if open_char == '{' => Some(Context::BibStyle {
            prefix: chars[start + 1..col].iter().collect(),
            start: start + 1,
            end: close,
        }),
        "label" if open_char == '{' => Some(Context::Label {
            prefix: chars[start + 1..col].iter().collect(),
            start: start + 1,
            end: close,
        }),
        name if open_char == '{' && is_citation(name) => Some(Context::Citation {
            prefix: chars[start + 1..col].iter().collect(),
            start: start + 1,
            end: close,
        }),
        name if open_char == '{' && is_reference(name) => Some(Context::Label {
            prefix: chars[start + 1..col].iter().collect(),
            start: start + 1,
            end: close,
        }),
        name if open_char == '{' && is_file_command(name) => Some(Context::File {
            prefix: chars[start + 1..col].iter().collect(),
            start: start + 1,
            end: close,
            graphics: name == "includegraphics" || name == "includesvg",
        }),
        _ => None,
    }
}

/// Whether the cursor sits inside math, for ranking the popup.
#[allow(clippy::too_many_lines)]
pub fn math_at(text: &str, char_index: usize) -> bool {
    const IGNORED: [&str; 5] = ["verbatim", "verbatim*", "lstlisting", "minted", "comment"];
    const MATH_ENVS: [&str; 28] = [
        "equation",
        "equation*",
        "align",
        "align*",
        "gather",
        "gather*",
        "multline",
        "multline*",
        "eqnarray",
        "eqnarray*",
        "displaymath",
        "math",
        "flalign",
        "flalign*",
        "alignat",
        "alignat*",
        "split",
        "cases",
        "matrix",
        "pmatrix",
        "bmatrix",
        "vmatrix",
        "Vmatrix",
        "smallmatrix",
        "array",
        "subequations",
        "dmath",
        "dgroup",
    ];
    let bytes = text.as_bytes();
    let limit = text
        .char_indices()
        .nth(char_index)
        .map_or(bytes.len(), |(index, _)| index);
    let mut inline = false;
    let mut display = false;
    let mut environments: Vec<String> = Vec::new();
    let mut verbatim: Option<String> = None;
    let mut i = 0;

    while i < limit {
        if let Some(name) = verbatim.as_ref() {
            let needle = format!("\\end{{{name}}}");
            if let Some(offset) = text[i..limit].find(&needle) {
                i += offset + needle.len();
                verbatim = None;
                continue;
            }
            return false;
        }
        if bytes[i] == b'%' && !byte_escaped(bytes, i) {
            while i < limit && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'$' {
            let run = bytes[i..limit]
                .iter()
                .take_while(|byte| **byte == b'$')
                .count();
            if run >= 2 {
                display = !display;
                i += run;
            } else {
                inline = !inline;
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'\\' {
            let next = bytes.get(i + 1).copied();
            match next {
                Some(b'[') => {
                    display = true;
                    i += 2;
                    continue;
                }
                Some(b']') => {
                    display = false;
                    i += 2;
                    continue;
                }
                Some(b'(') => {
                    inline = true;
                    i += 2;
                    continue;
                }
                Some(b')') => {
                    inline = false;
                    i += 2;
                    continue;
                }
                _ => {}
            }
            if let Some((word, after)) = control_word(text, i) {
                if matches!(word.as_str(), "begin" | "end") {
                    if let Some((name, after_group)) = braced_at(text, after) {
                        let name = name.trim().to_string();
                        if word == "begin" {
                            if IGNORED.contains(&name.as_str()) {
                                verbatim = Some(name);
                            } else if MATH_ENVS.contains(&name.as_str()) {
                                environments.push(name);
                            }
                        } else if let Some(index) =
                            environments.iter().rposition(|open| open == &name)
                        {
                            environments.remove(index);
                        }
                        i = after_group;
                        continue;
                    }
                }
                i = after;
                continue;
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    inline || display || !environments.is_empty()
}

fn control_word(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    (i > start + 1).then(|| (text[start + 1..i].to_string(), i))
}

fn braced_at(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut j = i;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => {
                j += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[i + 1..j].to_string(), j + 1));
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

fn byte_escaped(bytes: &[u8], index: usize) -> bool {
    let mut count = 0;
    let mut i = index;
    while i > 0 && bytes[i - 1] == b'\\' {
        count += 1;
        i -= 1;
    }
    count % 2 == 1
}

fn is_citation(name: &str) -> bool {
    matches!(
        name,
        "cite"
            | "citep"
            | "citet"
            | "citealp"
            | "citealt"
            | "citeauthor"
            | "citeyear"
            | "Cite"
            | "parencite"
            | "Parencite"
            | "textcite"
            | "Textcite"
            | "footcite"
            | "autocite"
            | "Autocite"
            | "supercite"
            | "nocite"
    )
}

fn is_reference(name: &str) -> bool {
    matches!(
        name,
        "ref" | "eqref" | "pageref" | "autoref" | "cref" | "Cref" | "vref" | "nameref"
    )
}

fn is_file_command(name: &str) -> bool {
    matches!(
        name,
        "input"
            | "include"
            | "subfile"
            | "includegraphics"
            | "includesvg"
            | "bibliography"
            | "addbibresource"
            | "lstinputlisting"
            | "verbatiminput"
    )
}

/// The index of the backslash of a control sequence that ends at `col`.
fn command_start(chars: &[char], col: usize) -> Option<usize> {
    if col == 0 {
        return None;
    }
    let mut i = col;
    while i > 0 && (chars[i - 1].is_ascii_alphabetic() || chars[i - 1] == '*') {
        i -= 1;
    }
    if i == 0 || chars[i - 1] != '\\' {
        return None;
    }
    if escaped(chars, i - 1) {
        return None;
    }
    Some(i - 1)
}

/// The innermost unmatched `{` or `[` before `col`, with its character index.
fn innermost_group(chars: &[char], col: usize) -> Option<(usize, usize, char)> {
    let mut braces = 0i32;
    let mut brackets = 0i32;
    let mut i = col;
    while i > 0 {
        i -= 1;
        if escaped(chars, i) {
            continue;
        }
        match chars[i] {
            '}' => braces += 1,
            '{' if braces > 0 => braces -= 1,
            '{' => return Some((i, col, '{')),
            ']' => brackets += 1,
            '[' if brackets > 0 => brackets -= 1,
            '[' => return Some((i, col, '[')),
            _ => {}
        }
    }
    None
}

/// The control word just before an opening group, skipping optional
/// bracketed arguments such as `\includegraphics[width=2cm]{`.
fn command_before(chars: &[char], open: usize) -> Option<String> {
    let mut i = open;
    loop {
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        if i > 0 && chars[i - 1] == ']' {
            let mut depth = 1i32;
            i -= 1;
            while i > 0 {
                i -= 1;
                if escaped(chars, i) {
                    continue;
                }
                match chars[i] {
                    ']' => depth += 1,
                    '[' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        break;
    }
    let end = i;
    let mut start = end;
    while start > 0 && chars[start - 1].is_ascii_alphabetic() {
        start -= 1;
    }
    if start == end || start == 0 || chars[start - 1] != '\\' || escaped(chars, start - 1) {
        return None;
    }
    Some(chars[start..end].iter().collect())
}

/// For `\usepackage{amsmath, xco|}` the replacement starts after the comma.
fn list_prefix(chars: &[char], open: usize, col: usize) -> (usize, String) {
    let content = &chars[open + 1..col];
    let start = content
        .iter()
        .rposition(|ch| *ch == ',')
        .map_or(open + 1, |index| open + 2 + index);
    let mut prefix_start = start;
    while prefix_start < col && chars[prefix_start].is_whitespace() {
        prefix_start += 1;
    }
    let prefix = chars[prefix_start..col].iter().collect();
    (prefix_start, prefix)
}

fn escaped(chars: &[char], index: usize) -> bool {
    let mut count = 0;
    let mut i = index;
    while i > 0 && chars[i - 1] == '\\' {
        count += 1;
        i -= 1;
    }
    count % 2 == 1
}

/// Build the popup's items for a context.
pub fn items(index: &CompletionIndex, context: &Context) -> Vec<Item> {
    items_in(index, context, false)
}

/// Build the popup's items, with the cursor's math context for ranking.
pub fn items_in(index: &CompletionIndex, context: &Context, math: bool) -> Vec<Item> {
    match context {
        Context::Command { prefix, .. } => command_items(index, prefix, math),
        Context::Environment {
            prefix, closing, ..
        } => environment_items(index, prefix, *closing),
        Context::Package { prefix, .. } => braced(filter(
            index.packages.iter(),
            prefix,
            ItemKind::Package,
            std::string::ToString::to_string,
        )),
        Context::Label { prefix, .. } => braced(filter(
            index.labels.iter(),
            prefix,
            ItemKind::Label,
            std::string::ToString::to_string,
        )),
        Context::Citation { prefix, .. } => braced(filter(
            index.citations.iter(),
            prefix,
            ItemKind::Citation,
            std::string::ToString::to_string,
        )),
        Context::File {
            prefix, graphics, ..
        } => {
            let source = if *graphics {
                &index.graphics
            } else {
                &index.files
            };
            braced(filter(source.iter(), prefix, ItemKind::File, |name| {
                name.to_string()
            }))
        }
        Context::BibStyle { prefix, .. } => braced(filter(
            index.bib_styles.iter(),
            prefix,
            ItemKind::BibStyle,
            std::string::ToString::to_string,
        )),
    }
}

fn filter<'a>(
    source: impl Iterator<Item = &'a String>,
    prefix: &str,
    kind: ItemKind,
    label: impl Fn(&str) -> String,
) -> Vec<Item> {
    let mut names: Vec<&String> = source.filter(|name| name.starts_with(prefix)).collect();
    names.sort_by_key(|name| (name.len(), (*name).clone()));
    names
        .into_iter()
        .take(MAX_ITEMS)
        .map(|name| Item::plain(label(name), name.clone(), String::new(), kind))
        .collect()
}

/// Argument items close the group they sit in.
fn braced(mut items: Vec<Item>) -> Vec<Item> {
    for item in &mut items {
        if !item.insert.ends_with('}') {
            item.insert.push('}');
        }
    }
    items
}

fn command_items(index: &CompletionIndex, prefix: &str, math: bool) -> Vec<Item> {
    let mut definitions: Vec<&Definition> = index
        .commands
        .iter()
        .filter(|definition| definition.name.starts_with(prefix))
        .collect();
    definitions.sort_by(|left, right| {
        command_score(index, right, math)
            .cmp(&command_score(index, left, math))
            .then_with(|| left.name.cmp(&right.name))
    });
    definitions
        .into_iter()
        .take(MAX_ITEMS)
        .filter_map(|definition| command_candidate(definition, prefix))
        .collect()
}

/// The popup hides the command you have already typed. A template that adds
/// something, such as `\frac{}{}` or `\sum_{}^{}`, stays and is labelled
/// with its insertion.
fn command_candidate(definition: &Definition, prefix: &str) -> Option<Item> {
    let mut item = command_item(definition);
    if definition.name != prefix {
        return Some(item);
    }
    if item.insert == item.label {
        return None;
    }
    item.label.clone_from(&item.insert);
    item.detail = format!("{} · template", item.detail);
    Some(item)
}

fn command_score(index: &CompletionIndex, definition: &Definition, math: bool) -> i32 {
    let mut score = i32::try_from(knowledge::popularity(&definition.name)).unwrap_or(0);
    score += i32::try_from(
        index
            .usage
            .get(&definition.name)
            .copied()
            .unwrap_or(0)
            .min(10),
    )
    .unwrap_or(0)
        * 12;
    if index.loaded.contains(&definition.package) {
        score += 15;
    }
    if definition.package == "project" {
        score += 20;
    }
    let mathy = knowledge::is_math(&definition.name) || is_math_package(&definition.package);
    if math && mathy {
        score += 30;
    } else if !math && !mathy {
        score += 5;
    }
    if !knowledge::describe(&definition.name).is_empty() {
        score += 5;
    }
    score - i32::try_from(definition.name.chars().count()).unwrap_or(0)
}

fn is_math_package(package: &str) -> bool {
    matches!(
        package,
        "fontmath"
            | "amsmath"
            | "amssymb"
            | "amsfonts"
            | "mathtools"
            | "physics"
            | "unicode-math"
            | "stmaryrd"
            | "mathrsfs"
            | "bm"
    )
}

fn command_item(definition: &Definition) -> Item {
    let mut insert = format!("\\{}", definition.name);
    let mut tab_stops = Vec::new();
    if let Some((lower, upper)) = knowledge::scripts(&definition.name) {
        if lower {
            insert.push_str("_{}");
            tab_stops.push(insert.chars().count() - 1);
        }
        if upper {
            insert.push_str("^{}");
            tab_stops.push(insert.chars().count() - 1);
        }
    } else if definition.optional > 0 && knowledge::optional_template(&definition.name) {
        for _ in 0..definition.optional {
            insert.push('[');
            tab_stops.push(insert.chars().count());
            insert.push(']');
        }
        for _ in 0..definition.mandatory {
            insert.push('{');
            tab_stops.push(insert.chars().count());
            insert.push('}');
        }
    } else if knowledge::scripts(&definition.name).is_none() {
        for _ in 0..definition.mandatory {
            insert.push('{');
            tab_stops.push(insert.chars().count());
            insert.push('}');
        }
    }
    let description = knowledge::describe(&definition.name);
    let detail = if description.is_empty() {
        definition.detail()
    } else {
        format!("{description} · {}", definition.package)
    };
    let mut item = Item::plain(
        format!("\\{}", definition.name),
        insert,
        detail,
        ItemKind::Command,
    );
    item.tab_stops = tab_stops;
    item
}

fn environment_items(index: &CompletionIndex, prefix: &str, closing: bool) -> Vec<Item> {
    let mut environments: Vec<&Definition> = index
        .environments
        .iter()
        .filter(|definition| definition.name.starts_with(prefix))
        .collect();
    environments.sort_by_key(|definition| (definition.name.len(), definition.name.clone()));

    let mut items = Vec::new();
    for definition in environments.into_iter().take(MAX_ITEMS) {
        items.push(Item::plain(
            definition.name.clone(),
            format!("{}}}", definition.name),
            definition.detail(),
            ItemKind::Environment,
        ));
        if !closing {
            if let Some(skeleton) = skeleton(&definition.name) {
                let mut item = Item::plain(
                    format!("{} *", definition.name),
                    skeleton.insert,
                    format!("{} with a skeleton", definition.name),
                    ItemKind::Environment,
                );
                item.tab_stops = skeleton.tab_stops;
                item.rich = true;
                items.push(item);
            }
        }
    }
    items
}

struct Skeleton {
    insert: String,
    tab_stops: Vec<usize>,
}

impl Skeleton {
    fn new(name: &str, body: &str) -> Self {
        let insert = format!("{name}}}\n{body}\n\\end{{{name}}}");
        Self {
            insert,
            tab_stops: Vec::new(),
        }
    }

    fn stop(mut self, needle: &str) -> Self {
        let mut offset = 0;
        let mut found = false;
        for line in self.insert.split_inclusive('\n') {
            if let Some(index) = line.find(needle) {
                self.tab_stops.push(offset + index + needle.chars().count());
                found = true;
                break;
            }
            offset += line.chars().count();
        }
        debug_assert!(found, "skeleton stop not found");
        self
    }

    fn first_stop(mut self) -> Self {
        self.tab_stops
            .insert(0, self.insert.find('\n').map_or(0, |index| index + 1) + 2);
        self
    }
}

/// The richer item's body for a known float or list. Body lines are indented
/// two spaces; tab stops land inside the caption, label or item.
fn skeleton(name: &str) -> Option<Skeleton> {
    let name = name.trim_end_matches('*');
    match name {
        "figure" | "figure*" => Some(
            Skeleton::new(
                name,
                "  \\centering\n  \n  \\caption{}\n  \\label{fig:}",
            )
            .stop("\\caption{}")
            .stop("\\label{fig:}")
            .first_stop(),
        ),
        "table" | "table*" => Some(
            Skeleton::new(
                name,
                "  \\centering\n  \\begin{tabular}{}\n    \n  \\end{tabular}\n  \\caption{}\n  \\label{tab:}",
            )
            .stop("\\begin{tabular}{}")
            .stop("\\caption{}")
            .stop("\\label{tab:}")
            .first_stop(),
        ),
        "equation" | "equation*" | "align" | "align*" | "gather" | "gather*"
        | "tikzpicture" | "minipage" | "proof" => {
            Some(Skeleton::new(name, "  ").first_stop())
        }
        "itemize" | "enumerate" => Some(
            Skeleton::new(name, "  \\item ")
                .stop("\\item ")
                .first_stop(),
        ),
        "description" => Some(
            Skeleton::new(name, "  \\item[] ")
                .stop("\\item[]")
                .first_stop(),
        ),
        _ => None,
    }
}

/// The environment name when the cursor sits just after `\begin{name}` on an
/// otherwise finished line. Drives smart Enter.
pub fn environment_just_opened(line: &str, col: usize) -> Option<String> {
    let trimmed = line.trim_end();
    if col < trimmed.chars().count() {
        return None;
    }
    let start = trimmed.rfind("\\begin{")?;
    let rest = &trimmed[start + "\\begin{".len()..];
    let name = rest.strip_suffix('}')?;
    if name.is_empty() || name.contains('{') || name.contains('}') {
        return None;
    }
    Some(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: &str, col: usize) -> Option<Context> {
        detect(line, col)
    }

    #[test]
    fn detects_a_command_prefix() {
        let line = "Text \\sec";
        let context = at(line, line.chars().count()).unwrap();
        assert_eq!(
            context,
            Context::Command {
                prefix: "sec".into(),
                start: 5
            }
        );
        assert_eq!(context.range(), (5, 9));
    }

    #[test]
    fn detects_an_environment() {
        let line = "\\begin{fig";
        let context = at(line, line.chars().count()).unwrap();
        assert_eq!(
            context,
            Context::Environment {
                prefix: "fig".into(),
                start: 7,
                end: 10,
                closing: false
            }
        );
    }

    #[test]
    fn detects_a_closing_environment() {
        let context = at("\\end{equ", 8).unwrap();
        assert!(matches!(
            context,
            Context::Environment { closing: true, .. }
        ));
    }

    #[test]
    fn detects_package_lists() {
        let line = "\\usepackage{amsmath, xco";
        let context = at(line, line.chars().count()).unwrap();
        match context {
            Context::Package { prefix, start, .. } => {
                assert_eq!(prefix, "xco");
                assert_eq!(start, 21);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn detects_references_and_citations() {
        assert!(matches!(at("\\ref{sec:", 9), Some(Context::Label { .. })));
        assert!(matches!(
            at("\\cite{knu", 9),
            Some(Context::Citation { .. })
        ));
        assert!(matches!(
            at("\\includegraphics[width=2cm]{fig", 31),
            Some(Context::File { graphics: true, .. })
        ));
    }

    #[test]
    fn plain_text_is_not_completion() {
        assert!(at("hello wor", 9).is_none());
        assert!(at("\\textbf{hel", 11).is_none());
    }

    #[test]
    fn builds_signature_templates() {
        let index = CompletionIndex::baseline();
        let context = Context::Command {
            prefix: "fra".into(),
            start: 0,
        };
        let found = items(&index, &context);
        let frac = found.iter().find(|item| item.label == "\\frac").unwrap();
        assert_eq!(frac.insert, "\\frac{}{}");
        assert_eq!(frac.tab_stops, vec![6, 8]);
        let sqrt_context = Context::Command {
            prefix: "sqr".into(),
            start: 0,
        };
        let roots = items(&index, &sqrt_context);
        let sqrt = roots.iter().find(|item| item.label == "\\sqrt").unwrap();
        assert_eq!(sqrt.insert, "\\sqrt[]{}");
        let section_context = Context::Command {
            prefix: "sect".into(),
            start: 0,
        };
        let sections = items(&index, &section_context);
        let section = sections
            .iter()
            .find(|item| item.label == "\\section")
            .unwrap();
        assert_eq!(section.insert, "\\section{}");
    }

    #[test]
    fn exact_commands_are_hidden_and_symbols_win() {
        let index = CompletionIndex::baseline();
        let context = Context::Command {
            prefix: "inf".into(),
            start: 0,
        };
        let found = items(&index, &context);
        assert!(!found.iter().any(|item| item.label == "\\inf"));
        assert_eq!(found[0].label, "\\infty");
        assert!(found.iter().any(|item| item.label == "\\inf_{}"));
    }

    #[test]
    fn big_operators_get_script_templates() {
        let index = CompletionIndex::baseline();
        let context = Context::Command {
            prefix: "sum".into(),
            start: 0,
        };
        let found = items(&index, &context);
        let sum = found
            .iter()
            .find(|item| item.label == "\\sum_{}^{}")
            .expect("sum template");
        assert_eq!(sum.insert, "\\sum_{}^{}");
        assert_eq!(sum.tab_stops, vec![6, 9]);
        assert!(!found.iter().any(|item| item.label == "\\sum"));
    }

    #[test]
    fn usage_and_math_context_raise_the_score() {
        let mut index = CompletionIndex::baseline();
        let math = Definition {
            name: "zzmath".into(),
            kind: crate::tex::knowledge::Kind::Command,
            mandatory: 0,
            optional: 0,
            package: "fontmath".into(),
        };
        let text = Definition {
            name: "zztext".into(),
            kind: crate::tex::knowledge::Kind::Command,
            mandatory: 0,
            optional: 0,
            package: "latex".into(),
        };
        assert!(command_score(&index, &math, true) > command_score(&index, &math, false));
        assert!(command_score(&index, &text, false) > command_score(&index, &text, true));
        let before = command_score(&index, &math, true);
        index.usage.insert("zzmath".into(), 5);
        assert!(command_score(&index, &math, true) > before);
    }

    #[test]
    fn environments_offer_plain_and_rich() {
        let index = CompletionIndex::baseline();
        let context = Context::Environment {
            prefix: "fig".into(),
            start: 0,
            end: 3,
            closing: false,
        };
        let items = items(&index, &context);
        assert!(items.iter().any(|item| item.label == "figure"));
        let rich = items.iter().find(|item| item.rich).unwrap();
        assert_eq!(rich.label, "figure *");
        assert!(rich.insert.contains("\\caption{}"));
        assert!(!rich.tab_stops.is_empty());
    }

    #[test]
    fn math_context_tracks_delimiters_and_environments() {
        assert!(math_at("$x", 2));
        assert!(!math_at("text $x$ ", 9));
        assert!(math_at("\\[ x", 4));
        assert!(math_at("\\begin{equation}\nx", 20));
        assert!(math_at("50\\% $x", 7));
        assert!(!math_at("50\\% text", 10));
    }

    #[test]
    fn smart_enter_sees_an_opened_environment() {
        assert_eq!(
            environment_just_opened("\\begin{itemize}", 15),
            Some("itemize".into())
        );
        assert_eq!(environment_just_opened("\\begin{itemize} x", 18), None);
    }
}
