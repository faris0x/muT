// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Root-relative path rules, placement and resolution.

use std::path::{Path, PathBuf};

use super::layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Input,
    Include,
    Subfile,
    Graphics,
    Svg,
    Bibliography,
    BibStyle,
    Code,
    Package,
    DocumentClass,
}

impl Target {
    pub fn from_command(name: &str) -> Option<Self> {
        match name {
            "input" => Some(Self::Input),
            "include" => Some(Self::Include),
            "subfile" => Some(Self::Subfile),
            "includegraphics" => Some(Self::Graphics),
            "includesvg" => Some(Self::Svg),
            "bibliography" | "addbibresource" => Some(Self::Bibliography),
            "bibliographystyle" => Some(Self::BibStyle),
            "lstinputlisting" | "verbatiminput" | "inputminted" => Some(Self::Code),
            "usepackage" => Some(Self::Package),
            "documentclass" => Some(Self::DocumentClass),
            _ => None,
        }
    }

    pub fn allows(self, directory: &str) -> bool {
        match self {
            Self::Input => directory == "sections" || directory == "build",
            Self::Include | Self::Subfile => directory == "sections",
            Self::Graphics | Self::Svg => directory == "figures",
            Self::Bibliography => directory == "bib",
            Self::BibStyle | Self::Package | Self::DocumentClass => directory == "sty",
            Self::Code => directory == "data" || directory == "scripts",
        }
    }

    pub fn directory_hint(self) -> &'static str {
        match self {
            Self::Input => "sections/ or build/",
            Self::Include | Self::Subfile => "sections/",
            Self::Graphics | Self::Svg => "figures/",
            Self::Bibliography => "bib/",
            Self::BibStyle | Self::Package | Self::DocumentClass => "sty/",
            Self::Code => "data/ or scripts/",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathError {
    Absolute,
    Parent,
    Dynamic,
    Syntax(String),
    Placement {
        directory: String,
        hint: &'static str,
    },
    Extension(String),
    Missing,
}

impl PathError {
    pub fn rule(&self) -> &'static str {
        match self {
            Self::Absolute => "path.absolute",
            Self::Parent => "path.parent",
            Self::Dynamic => "path.dynamic",
            Self::Syntax(_) => "path.syntax",
            Self::Placement { .. } => "path.placement",
            Self::Extension(_) => "path.extension",
            Self::Missing => "path.missing",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Absolute => "absolute paths are forbidden, use a root-relative path".to_string(),
            Self::Parent => "`./` and `../` are forbidden, use a root-relative path".to_string(),
            Self::Dynamic => "computed paths are forbidden, write the path literally".to_string(),
            Self::Syntax(path) => format!("`{path}` is not a valid root-relative path"),
            Self::Placement { directory, hint } => {
                format!("files of this kind belong under {hint}; move them out of `{directory}/`")
            }
            Self::Extension(extension) => {
                format!("extension `{extension}` is not allowed here")
            }
            Self::Missing => "referenced file does not exist".to_string(),
        }
    }
}

/// Normalize a path as written in TeX. No filesystem access.
pub fn normalize(raw: &str) -> Result<PathBuf, PathError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(PathError::Syntax(raw.to_string()));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.contains(':') {
        return Err(PathError::Absolute);
    }
    if raw.contains('\\') || raw.contains(['{', '}', '#', '*', '?', '~', '"', '|', '<', '>']) {
        return Err(PathError::Dynamic);
    }
    if raw.contains("//") || raw.ends_with('/') {
        return Err(PathError::Syntax(raw.to_string()));
    }
    let mut normalized = PathBuf::new();
    let segments: Vec<&str> = raw.split('/').collect();
    for (index, segment) in segments.iter().enumerate() {
        if *segment == ".." || *segment == "." {
            return Err(PathError::Parent);
        }
        let last = index + 1 == segments.len();
        let ok = if last && segment.contains('.') {
            layout::valid_file_name(segment)
        } else {
            layout::valid_dir_name(segment)
        };
        if !ok {
            return Err(PathError::Syntax(raw.to_string()));
        }
        normalized.push(segment);
    }
    Ok(normalized)
}

#[derive(Debug, Clone)]
pub struct Resolved {
    /// Path relative to the project root, with the natural extension applied.
    pub relative: PathBuf,
    /// Absolute path on disk.
    pub absolute: PathBuf,
    pub generated: bool,
}

/// Resolve a reference for a target kind. `root` is the project root.
pub fn resolve(root: &Path, raw: &str, target: Target) -> Result<Resolved, PathError> {
    let relative = normalize(raw)?;
    let directory = relative
        .components()
        .next()
        .and_then(|component| component.as_os_str().to_str())
        .unwrap_or_default()
        .to_string();
    if !target.allows(&directory) {
        return Err(PathError::Placement {
            directory,
            hint: target.directory_hint(),
        });
    }
    let generated = directory == "build";
    let candidates = candidates(&relative, target);
    for candidate in candidates {
        let absolute = root.join(&candidate);
        if generated || absolute.is_file() {
            return Ok(Resolved {
                relative: candidate,
                absolute,
                generated,
            });
        }
    }
    // Fall through with a missing reference, keeping the first candidate so
    // the issue names a real path.
    let candidate = extension_for(&relative, target);
    Ok(Resolved {
        relative: candidate.clone(),
        absolute: root.join(candidate),
        generated,
    })
}

/// Extension to apply when the reference omits one.
fn natural_extension(target: Target) -> Option<&'static str> {
    match target {
        Target::Input | Target::Include | Target::Subfile => Some("tex"),
        Target::Bibliography => Some("bib"),
        Target::BibStyle => Some("bst"),
        Target::Package => Some("sty"),
        Target::DocumentClass => Some("cls"),
        Target::Graphics | Target::Svg | Target::Code => None,
    }
}

fn has_extension(path: &Path) -> bool {
    path.extension().is_some()
}

fn extension_for(relative: &Path, target: Target) -> PathBuf {
    match target {
        Target::Graphics => {
            if has_extension(relative) {
                relative.to_path_buf()
            } else {
                relative.with_extension("pdf")
            }
        }
        _ => match natural_extension(target) {
            Some(extension) if !has_extension(relative) => relative.with_extension(extension),
            _ => relative.to_path_buf(),
        },
    }
}

fn candidates(relative: &Path, target: Target) -> Vec<PathBuf> {
    match target {
        Target::Graphics => {
            let mut candidates = Vec::new();
            if has_extension(relative) {
                candidates.push(relative.to_path_buf());
            } else {
                for extension in layout::IMAGE_EXTENSIONS {
                    candidates.push(relative.with_extension(extension));
                }
            }
            candidates
        }
        Target::Svg => vec![if has_extension(relative) {
            relative.to_path_buf()
        } else {
            relative.with_extension("svg")
        }],
        _ => vec![extension_for(relative, target)],
    }
}

/// True when the resolved file exists or is allowed to be generated.
pub fn exists(resolved: &Resolved) -> bool {
    resolved.generated || resolved.absolute.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_paths() {
        assert_eq!(
            normalize("sections/01-intro").unwrap(),
            PathBuf::from("sections/01-intro")
        );
        assert_eq!(
            normalize("figures/band-structure.pdf").unwrap(),
            PathBuf::from("figures/band-structure.pdf")
        );
    }

    #[test]
    fn rejects_escapes() {
        assert_eq!(normalize("/etc/passwd"), Err(PathError::Absolute));
        assert_eq!(normalize("../main"), Err(PathError::Parent));
        assert_eq!(normalize("./main"), Err(PathError::Parent));
        assert_eq!(normalize("sections/../main"), Err(PathError::Parent));
    }

    #[test]
    fn rejects_computed_paths() {
        assert_eq!(normalize("sections/\\jobname"), Err(PathError::Dynamic));
        assert_eq!(normalize("figures/#1"), Err(PathError::Dynamic));
        assert_eq!(normalize("bib/*"), Err(PathError::Dynamic));
    }

    #[test]
    fn rejects_bad_segments() {
        assert!(matches!(
            normalize("Sections/intro"),
            Err(PathError::Syntax(_))
        ));
        assert!(matches!(
            normalize("sections/intro_file"),
            Err(PathError::Syntax(_))
        ));
    }

    #[test]
    fn applies_natural_extensions() {
        assert_eq!(
            extension_for(Path::new("sections/intro"), Target::Input),
            PathBuf::from("sections/intro.tex")
        );
        assert_eq!(
            extension_for(Path::new("bib/refs"), Target::Bibliography),
            PathBuf::from("bib/refs.bib")
        );
        assert_eq!(
            extension_for(Path::new("figures/plot"), Target::Graphics),
            PathBuf::from("figures/plot.pdf")
        );
    }

    #[test]
    fn enforces_placement() {
        let root = Path::new("/nonexistent");
        let error = resolve(root, "sections/plot.png", Target::Graphics).unwrap_err();
        assert!(matches!(error, PathError::Placement { .. }));
        let error = resolve(root, "figures/plot.tex", Target::Input).unwrap_err();
        assert!(matches!(error, PathError::Placement { .. }));
    }

    #[test]
    fn build_references_are_generated_and_exempt() {
        let root = Path::new("/nonexistent");
        let resolved = resolve(root, "build/version.tex", Target::Input).unwrap();
        assert!(resolved.generated);
        assert!(exists(&resolved));
    }

    #[test]
    fn missing_files_resolve_but_do_not_exist() {
        let root = Path::new("/nonexistent");
        let resolved = resolve(root, "sections/missing", Target::Input).unwrap();
        assert_eq!(resolved.relative, PathBuf::from("sections/missing.tex"));
        assert!(!exists(&resolved));
    }
}
