// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! `mutproject.toml`, schema 1.

use std::path::Path;

use serde::Deserialize;

use crate::tex::TexEngine;

pub const FILE_NAME: &str = "mutproject.toml";
pub const SUPPORTED_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectManifest {
    pub schema: u32,
    pub entrypoints: Vec<String>,
    pub default: String,
    pub shell_escape: bool,
    pub engine: TexEngine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    Missing,
    Read(String),
    Parse(String),
    Schema(u32),
    Entrypoints,
    Default,
    Engine(String),
}

impl ManifestError {
    pub fn rule(&self) -> &'static str {
        match self {
            Self::Missing | Self::Read(_) | Self::Parse(_) | Self::Schema(_) => "root.manifest",
            Self::Entrypoints => "entrypoint.list",
            Self::Default => "entrypoint.default",
            Self::Engine(_) => "build.engine",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Missing => format!("{FILE_NAME} is missing"),
            Self::Read(error) => format!("{FILE_NAME} could not be read: {error}"),
            Self::Parse(error) => format!("{FILE_NAME} is not valid schema 1: {error}"),
            Self::Schema(schema) => {
                format!("schema {schema} is not supported, expected {SUPPORTED_SCHEMA}")
            }
            Self::Entrypoints => {
                "entrypoints must be a non-empty list of unique root .tex file names".to_string()
            }
            Self::Default => "default must name one of the entrypoints".to_string(),
            Self::Engine(engine) => {
                format!("engine `{engine}` is not supported, use `pdflatex` or `xelatex`")
            }
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    schema: u32,
    project: RawProject,
    #[serde(default)]
    build: Option<RawBuild>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProject {
    entrypoints: Vec<String>,
    default: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBuild {
    #[serde(default)]
    shell_escape: bool,
    #[serde(default)]
    engine: Option<String>,
}

/// Parse and validate the manifest text.
pub fn parse(text: &str) -> Result<ProjectManifest, ManifestError> {
    let raw: Raw = toml::from_str(text).map_err(|error| ManifestError::Parse(error.to_string()))?;
    if raw.schema != SUPPORTED_SCHEMA {
        return Err(ManifestError::Schema(raw.schema));
    }
    let entrypoints = raw.project.entrypoints;
    if entrypoints.is_empty()
        || entrypoints.len() != unique_count(&entrypoints)
        || entrypoints.iter().any(|name| !is_entrypoint_name(name))
    {
        return Err(ManifestError::Entrypoints);
    }
    if !entrypoints.iter().any(|name| name == &raw.project.default) {
        return Err(ManifestError::Default);
    }
    let (shell_escape, engine) = match raw.build {
        Some(build) => {
            let engine = match build.engine.as_deref() {
                Some(name) => {
                    TexEngine::parse(name).ok_or_else(|| ManifestError::Engine(name.to_string()))?
                }
                None => TexEngine::PdfLatex,
            };
            (build.shell_escape, engine)
        }
        None => (false, TexEngine::PdfLatex),
    };
    Ok(ProjectManifest {
        schema: raw.schema,
        entrypoints,
        default: raw.project.default,
        shell_escape,
        engine,
    })
}

pub fn load(root: &Path) -> Result<ProjectManifest, ManifestError> {
    let path = root.join(FILE_NAME);
    if !path.is_file() {
        return Err(ManifestError::Missing);
    }
    let text =
        std::fs::read_to_string(&path).map_err(|error| ManifestError::Read(error.to_string()))?;
    parse(&text)
}

fn unique_count(names: &[String]) -> usize {
    let mut seen: Vec<&str> = Vec::with_capacity(names.len());
    for name in names {
        if !seen.contains(&name.as_str()) {
            seen.push(name);
        }
    }
    seen.len()
}

/// Entrypoint names are plain file names directly in the root.
fn is_entrypoint_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\'])
        && name.to_ascii_lowercase().ends_with(".tex")
        && name.len() > 4
        && super::layout::valid_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
schema = 1

[project]
entrypoints = ["main.tex", "cover-letter.tex"]
default = "main.tex"

[build]
shell_escape = false
"#;

    #[test]
    fn parses_a_valid_manifest() {
        let manifest = parse(GOOD).unwrap();
        assert_eq!(manifest.schema, 1);
        assert_eq!(manifest.default, "main.tex");
        assert_eq!(manifest.entrypoints.len(), 2);
        assert!(!manifest.shell_escape);
        assert_eq!(manifest.engine, TexEngine::PdfLatex);
    }

    #[test]
    fn parses_the_xelatex_engine() {
        let text = "schema = 1\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"main.tex\"\n[build]\nengine = \"xelatex\"\n";
        assert_eq!(parse(text).unwrap().engine, TexEngine::XeLatex);
    }

    #[test]
    fn rejects_an_unknown_engine() {
        let text = "schema = 1\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"main.tex\"\n[build]\nengine = \"lualatex\"\n";
        assert!(matches!(parse(text), Err(ManifestError::Engine(_))));
    }

    #[test]
    fn build_is_optional() {
        let text = "schema = 1\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"main.tex\"\n";
        assert!(!parse(text).unwrap().shell_escape);
    }

    #[test]
    fn rejects_unknown_keys() {
        let text = "schema = 1\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"main.tex\"\nengine = \"xelatex\"\n";
        assert!(parse(text).is_err());
    }

    #[test]
    fn rejects_a_wrong_schema() {
        let text = "schema = 2\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"main.tex\"\n";
        assert_eq!(parse(text), Err(ManifestError::Schema(2)));
    }

    #[test]
    fn rejects_duplicate_entrypoints() {
        let text = "schema = 1\n[project]\nentrypoints = [\"main.tex\", \"main.tex\"]\ndefault = \"main.tex\"\n";
        assert_eq!(parse(text), Err(ManifestError::Entrypoints));
    }

    #[test]
    fn rejects_a_default_outside_the_list() {
        let text = "schema = 1\n[project]\nentrypoints = [\"main.tex\"]\ndefault = \"other.tex\"\n";
        assert_eq!(parse(text), Err(ManifestError::Default));
    }

    #[test]
    fn rejects_a_nested_entrypoint() {
        let text = "schema = 1\n[project]\nentrypoints = [\"sections/main.tex\"]\ndefault = \"sections/main.tex\"\n";
        assert_eq!(parse(text), Err(ManifestError::Entrypoints));
    }

    #[test]
    fn rejects_an_empty_list() {
        let text = "schema = 1\n[project]\nentrypoints = []\ndefault = \"main.tex\"\n";
        assert_eq!(parse(text), Err(ManifestError::Entrypoints));
    }
}
