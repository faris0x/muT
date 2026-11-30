// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Layout rules: which entries may exist, how they are named, how deep they
//! may sit and which extensions belong in each directory.

use std::path::Path;

pub const ROOT_DIRS: [&str; 7] = [
    "sections", "figures", "data", "bib", "sty", "scripts", "build",
];

/// Infrastructure files that are not project sources.
pub const EXEMPT_FILES: [&str; 6] = [
    "README.md",
    "LICENSE",
    ".gitignore",
    ".gitattributes",
    ".editorconfig",
    "mutproject.toml",
];

/// Allowed repository metadata directories.
pub const META_DIRS: [&str; 2] = [".git", ".github"];

pub const IMAGE_EXTENSIONS: [&str; 6] = ["pdf", "png", "jpg", "jpeg", "svg", "eps"];
pub const DATA_EXTENSIONS: [&str; 4] = ["csv", "tsv", "dat", "json"];
pub const BIB_EXTENSIONS: [&str; 1] = ["bib"];
pub const STYLE_EXTENSIONS: [&str; 3] = ["sty", "cls", "bst"];
pub const MAX_DEPTH: usize = 3;

pub fn is_meta_dir(name: &str) -> bool {
    META_DIRS.contains(&name)
}

pub fn is_exempt_file(name: &str) -> bool {
    EXEMPT_FILES.contains(&name)
}

/// A top-level entry is allowed when it is metadata, an exempt file, one of
/// the fixed directories, or a declared entrypoint.
pub fn allowed_root_entry(name: &str, entrypoints: &[String]) -> bool {
    is_meta_dir(name)
        || ROOT_DIRS.contains(&name)
        || is_exempt_file(name)
        || entrypoints.iter().any(|entry| entry == name)
}

/// Source and asset names: lowercase, hyphenated, one extension.
pub fn valid_file_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    valid_stem(stem)
        && !extension.is_empty()
        && extension
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

pub fn valid_dir_name(name: &str) -> bool {
    valid_stem(name)
}

fn valid_stem(stem: &str) -> bool {
    let mut chars = stem.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    let mut last = first;
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return false;
        }
        last = c;
    }
    last.is_ascii_lowercase() || last.is_ascii_digit()
}

/// Section files carry an order prefix, `01-introduction.tex`.
pub fn has_section_prefix(name: &str) -> bool {
    let digits = name.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && name[digits..].starts_with('-')
}

/// Generic figure names are warnings, not errors.
pub fn generic_figure_name(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let lower = stem.to_ascii_lowercase();
    let stripped: String = lower
        .chars()
        .filter(|c| !c.is_ascii_digit() && *c != '-' && *c != '_')
        .collect();
    matches!(
        stripped.as_str(),
        "figure" | "fig" | "image" | "img" | "untitled" | "screenshot"
    )
}

/// Which extensions a directory accepts. `None` means the directory is not a
/// known content directory and is handled by the caller.
pub fn allowed_extensions(dir: &str) -> Option<&'static [&'static str]> {
    match dir {
        "sections" => Some(&["tex"]),
        "figures" => Some(&IMAGE_EXTENSIONS),
        "data" => Some(&DATA_EXTENSIONS),
        "bib" => Some(&BIB_EXTENSIONS),
        "sty" => Some(&STYLE_EXTENSIONS),
        _ => None,
    }
}

/// Directories deeper than `MAX_DEPTH` are forbidden. `relative` is the path
/// below the project root; a file at `sections/part/chapter/file.tex` has
/// depth 3.
pub fn depth_of(relative: &Path) -> usize {
    relative.components().count().saturating_sub(1)
}

pub fn depth_ok(relative: &Path) -> bool {
    depth_of(relative) <= MAX_DEPTH
}

/// Build artefacts and OS or editor droppings.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
pub fn generated_name(name: &str) -> bool {
    const SINGLE: [&str; 15] = [
        "aux",
        "log",
        "out",
        "toc",
        "lof",
        "lot",
        "bbl",
        "blg",
        "bcf",
        "fls",
        "nav",
        "snm",
        "vrb",
        "fdb_latexmk",
        "synctex",
    ];
    if name.ends_with('~') || name == ".DS_Store" || name == "Thumbs.db" {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with('.') && lower.ends_with(".swp") {
        return true;
    }
    if lower.ends_with(".run.xml") || lower.ends_with(".synctex.gz") {
        return true;
    }
    let extension = lower.rsplit_once('.').map(|(_, extension)| extension);
    extension.is_some_and(|extension| SINGLE.contains(&extension))
}

/// A generated path relative to the project root.
pub fn is_generated_path(relative: &Path) -> bool {
    if relative.starts_with("build") {
        return true;
    }
    let name = relative
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if generated_name(name) {
        return true;
    }
    // A compiled PDF at the root is a build artefact. Figure PDFs live under
    // figures/ and are assets.
    relative.components().count() == 1 && name.to_ascii_lowercase().ends_with(".pdf")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ordered_section_names() {
        assert!(valid_file_name("01-introduction.tex"));
        assert!(has_section_prefix("01-introduction.tex"));
        assert!(!has_section_prefix("introduction.tex"));
        assert!(valid_file_name("main.tex"));
        assert!(valid_file_name("cover-letter.tex"));
        assert!(valid_file_name("refs.bib"));
    }

    #[test]
    fn rejects_bad_names() {
        for name in [
            "Intro.tex",
            "intro_1.tex",
            "intro 1.tex",
            "-intro.tex",
            "intro-.tex",
            ".hidden.tex",
            "intro",
            "intro.tex.bak",
            "intro.tex.",
        ] {
            assert!(!valid_file_name(name), "{name} should be invalid");
        }
    }

    #[test]
    fn directory_names_follow_the_stem_rule() {
        assert!(valid_dir_name("sections"));
        assert!(valid_dir_name("part-1"));
        assert!(!valid_dir_name("Part"));
        assert!(!valid_dir_name("part_1"));
        assert!(!valid_dir_name("part-"));
    }

    #[test]
    fn root_entries_are_closed() {
        let entrypoints = vec!["main.tex".to_string(), "cover-letter.tex".to_string()];
        assert!(allowed_root_entry("main.tex", &entrypoints));
        assert!(allowed_root_entry("cover-letter.tex", &entrypoints));
        assert!(allowed_root_entry("sections", &entrypoints));
        assert!(allowed_root_entry("README.md", &entrypoints));
        assert!(allowed_root_entry(".git", &entrypoints));
        assert!(!allowed_root_entry("Makefile", &entrypoints));
        assert!(!allowed_root_entry("main2.tex", &entrypoints));
        assert!(!allowed_root_entry("figures2", &entrypoints));
    }

    #[test]
    fn depth_stops_at_three_directories() {
        assert!(depth_ok(Path::new("sections/part/chapter/file.tex")));
        assert!(!depth_ok(Path::new("sections/part/chapter/sub/file.tex")));
        assert!(depth_ok(Path::new("main.tex")));
    }

    #[test]
    fn detects_generated_names() {
        assert!(generated_name("main.aux"));
        assert!(generated_name("main.synctex.gz"));
        assert!(generated_name("main.run.xml"));
        assert!(generated_name("main.fdb_latexmk"));
        assert!(generated_name("paper.tex~"));
        assert!(!generated_name("main.tex"));
        assert!(!generated_name("refs.bib"));
    }

    #[test]
    fn generic_figures_are_flagged() {
        assert!(generic_figure_name("figure1.pdf"));
        assert!(generic_figure_name("image-2.png"));
        assert!(generic_figure_name("screenshot.png"));
        assert!(generic_figure_name("untitled.pdf"));
        assert!(!generic_figure_name("band-structure.pdf"));
    }
}
