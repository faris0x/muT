// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Shelf: TeX Live's files in packs, fetched once and kept.
//!
//! No TeX installation is involved. The release's index names every file's
//! pack; each pack is fetched from Shelf, checked against the release's pack
//! table, and kept in the cache. A project's own files are read from disk
//! first, as kpathsea's `.` would.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use phitex_live::dvipdf::{DpxFinder, Format as DpxFormat};
use phitex_live::host::Host;
use phitex_live::session::Job;
use phitex_shelf::{Fetch, Files, Index, PackSource, SCHEMAS, TL};
use phitex_tex::{Finder, FontIndex, ToolFinder, ToolSearch};

const RELEASE: &str = "tl2026.9";
/// The release's font index (Shelf's build keeps it beside its packs).
const FONT_INDEX: &str = "fonts/misc/partex/fontindex.pxfi";
const HOSTS: [&str; 2] = [
    "https://v1.shelf.phitex.org/tl2026/",
    "https://shelf-phitex-v1.pages.dev/tl2026/",
];

pub struct ShelfMachine {
    files: Arc<Files>,
    document_dir: PathBuf,
}

impl ShelfMachine {
    pub fn new(document_dir: &Path, cache: &Path) -> Result<Self, String> {
        let files = files(cache, "pdflatex")?;
        Ok(Self {
            files,
            document_dir: document_dir.to_path_buf(),
        })
    }

    fn project(&self, name: &str) -> Option<PathBuf> {
        let path = if Path::new(name).is_absolute() {
            PathBuf::from(name)
        } else {
            self.document_dir.join(name)
        };
        (std::fs::metadata(&path).is_ok_and(|meta| !meta.is_dir())
            && std::fs::File::open(&path).is_ok())
        .then_some(path)
    }
}

impl Host for ShelfMachine {
    fn locate(&self, name: &str) -> Option<PathBuf> {
        self.project(name).or_else(|| {
            self.files
                .find_in(name, "tex")
                .map(|(path, _)| PathBuf::from(path))
        })
    }

    fn locate_font(&self, name: &str) -> Option<PathBuf> {
        self.project(name)
            .or_else(|| self.files.locate(name).map(PathBuf::from))
    }

    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        let name = path.to_string_lossy();
        match self.files.read(&name) {
            Some(bytes) => Some(bytes.to_vec()),
            None if name.starts_with(TL) => None,
            None => std::fs::read(path).ok(),
        }
    }

    fn release(&self) -> String {
        format!("Shelf {}", self.files.index().release())
    }

    fn distribution(&self, path: &Path) -> bool {
        path.to_string_lossy().starts_with(TL)
    }

    fn has_format_file(&self, name: &str) -> bool {
        self.files.path_of(name).is_some()
    }

    fn format_finder(&self) -> Option<Finder> {
        let files = self.files.clone();
        Some(Arc::new(move |key: &str| {
            let (name, format) = lookup(key);
            files
                .find_in(name, format)
                .map(|(path, bytes)| (path, bytes.to_vec()))
        }))
    }

    fn content_key(&self) -> Option<phitex_tex::ContentKey> {
        let files = self.files.clone();
        Some(Arc::new(move |key: &str| {
            let (name, format) = lookup(key);
            files.key_in(name, format)
        }))
    }

    fn published_format(&self, name: &str) -> Option<Vec<u8>> {
        self.files.published_format(name)
    }

    fn publishes_format(&self, name: &str) -> bool {
        self.files.publishes_format(name)
    }

    fn tool_finder(&self) -> Option<ToolFinder> {
        let files = self.files.clone();
        let document_dir = self.document_dir.clone();
        Some(Arc::new(move |search: ToolSearch, name: &str| {
            let (name, format) = match search {
                ToolSearch::BibStyle => (with_suffix(name, ".bst"), "bst"),
                ToolSearch::BibData => (with_suffix(name, ".bib"), "bib"),
                ToolSearch::IndexStyle => (with_suffix(name, ".ist"), "ist"),
                ToolSearch::Mf => (name.to_string(), "mf"),
                ToolSearch::Web2c => (name.to_string(), "web2c"),
                ToolSearch::GsFont => return None,
            };

            let project = if Path::new(&name).is_absolute() {
                PathBuf::from(&name)
            } else {
                document_dir.join(&name)
            };
            if std::fs::metadata(&project).is_ok_and(|meta| !meta.is_dir()) {
                let bytes = std::fs::read(&project).ok()?;
                return Some((project.to_string_lossy().into_owned(), bytes));
            }

            files
                .find_in(&name, format)
                .map(|(path, bytes)| (path, bytes.to_vec()))
        }))
    }

    fn shell_hook(&self, job: &Job) -> Option<Arc<dyn phitex_tex::ShellHook>> {
        super::embedded::process_shell_hook(job)
    }

    fn dpx_finder(&self) -> Option<Arc<DpxFinder>> {
        let find_files = self.files.clone();
        let read_files = self.files.clone();
        let document = self.document_dir.clone();
        Some(Arc::new(DpxFinder::new(
            Box::new(move |name, format, _prog| {
                let name = String::from_utf8_lossy(name).into_owned();
                if let Some(path) = project_file(&document, &name) {
                    return Some(path.to_string_lossy().into_owned().into_bytes());
                }
                let suffix = dpx_suffix(format);
                let name = if suffix.is_empty() || name.contains('.') {
                    name
                } else {
                    format!("{name}{suffix}")
                };
                find_files
                    .find_in(&name, dpx_format(format))
                    .map(|(path, _)| path.into_bytes())
            }),
            Box::new(move |path| {
                let path = String::from_utf8_lossy(path).into_owned();
                match read_files.read(&path) {
                    Some(bytes) => Some(Arc::from(bytes.as_slice())),
                    None if path.starts_with(TL) => read_files
                        .find(&path)
                        .map(|(_, bytes)| Arc::from(bytes.as_slice())),
                    None => std::fs::read(&path).ok().map(Arc::from),
                }
            }),
        )))
    }

    fn xetex(&self) -> Option<phitex_tex::XeTeX> {
        let index = font_index(&self.files)?;
        let read_files = self.files.clone();
        let find_files = self.files.clone();
        let document = self.document_dir.clone();
        let mut xetex = phitex_live::xefonts::xetex_of(
            Box::new(move |path| match read_files.read(path) {
                Some(bytes) => Some(Arc::from(bytes.as_slice())),
                None if path.starts_with(TL) => read_files
                    .find(path)
                    .map(|(_, bytes)| Arc::from(bytes.as_slice())),
                None => std::fs::read(path).ok().map(Arc::from),
            }),
            Box::new(move |name, format| {
                let targets = phitex_live::xefonts::kpse_targets(name, format);
                if let Some(target) = targets
                    .iter()
                    .find(|target| project_file(&document, target).is_some())
                {
                    let given = target.starts_with('/')
                        || target.starts_with("./")
                        || target.starts_with("../");
                    return Some(if given {
                        target.clone()
                    } else {
                        format!("./{target}")
                    });
                }
                let kind = phitex_live::xefonts::kpse_kind(format);
                targets
                    .iter()
                    .find_map(|target| find_files.find_in(target, kind))
                    .map(|(path, _)| path)
            }),
            Some(index),
        );
        xetex.fonts_note = Some(Arc::from(phitex_live::xefonts::SHELF_FONTS_NOTE));
        Some(xetex)
    }
}

fn with_suffix(name: &str, suffix: &str) -> String {
    if name.ends_with(suffix) {
        name.to_string()
    } else {
        format!("{name}{suffix}")
    }
}

fn lookup(key: &str) -> (&str, &'static str) {
    match phitex_tex::font_name(key) {
        Some(name) => (name, phitex_shelf::format_of(name)),
        None => (key, "tex"),
    }
}

fn release() -> String {
    std::env::var("PHITEX_SHELF_RELEASE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| RELEASE.to_string())
}

fn release_dir(cache: &Path) -> PathBuf {
    cache.join("shelf").join(release())
}

static INDEX: Mutex<Option<(PathBuf, Arc<Index>)>> = Mutex::new(None);

fn index(cache: &Path) -> Result<Arc<Index>, String> {
    let mut cached = INDEX.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((dir, index)) = &*cached {
        if dir == cache {
            return Ok(index.clone());
        }
    }

    let release = release();
    let meta_bytes = cached_file(cache, &format!("release-{release}.json"))?;
    let meta: serde_json::Value = serde_json::from_slice(&meta_bytes)
        .map_err(|error| format!("Shelf's release-{release}.json: {error}"))?;
    let schema = meta["schema"].as_u64().unwrap_or(0);
    if !SCHEMAS.contains(&schema) {
        return Err(format!(
            "Shelf's {release} is schema {schema}: this build reads schema 1"
        ));
    }

    let text = |name: &str| -> Result<String, String> {
        let bytes = cached_file(cache, name)?;
        let plain =
            phitex_shelf::gunzip(&bytes).ok_or_else(|| format!("Shelf's {name}: not gzip"))?;
        String::from_utf8(plain).map_err(|_| format!("Shelf's {name}: not UTF-8"))
    };

    let index_name = meta["index"]
        .as_str()
        .ok_or("Shelf's release.json names no index")?;
    let table_name = meta["pack_table"]
        .as_str()
        .ok_or("Shelf's release.json names no pack table")?;
    let index = Index::new(&text(index_name)?, &meta).with_pack_table(&text(table_name)?)?;
    let index = Arc::new(index);
    *cached = Some((cache.to_path_buf(), index.clone()));
    Ok(index)
}

fn cached_file(cache: &Path, name: &str) -> Result<Vec<u8>, String> {
    let path = release_dir(cache).join(name);
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let bytes = get(name)?;
    keep(&path, &bytes)?;
    Ok(bytes)
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(true)
            .build()
            .new_agent()
    })
}

fn get(name: &str) -> Result<Vec<u8>, String> {
    let mut failures = Vec::new();
    for base in HOSTS {
        let url = format!("{base}{name}");
        match agent().get(&url).call() {
            Ok(mut response) => {
                return response
                    .body_mut()
                    .with_config()
                    .limit(1 << 30)
                    .read_to_vec()
                    .map_err(|error| format!("{url}: {error}"));
            }
            Err(error) => failures.push(format!("{url}: {error}")),
        }
    }
    Err(format!(
        "{name}: no Shelf host reached: {}",
        failures.join("; ")
    ))
}

fn keep(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, bytes).map_err(|error| format!("{}: {error}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|error| format!("{}: {error}", path.display()))
}

struct Packs {
    index: Arc<Index>,
    cache: PathBuf,
}

impl PackSource for Packs {
    fn pack(&self, id: &str) -> Result<Vec<u8>, String> {
        let path = release_dir(&self.cache)
            .join("h")
            .join(format!("{id}.pack"));
        if let Ok(bytes) = std::fs::read(&path) {
            return Ok(bytes);
        }
        let bytes = get(&format!("h/{id}.pack"))?;
        self.index.check(id, &bytes)?;
        keep(&path, &bytes)?;
        Ok(bytes)
    }
}

/// Read a distribution file's text, for the completion index. The index is
/// built off the UI thread, so fetching a pack here cannot stall the editor.
pub fn read_file(name: &str) -> Option<String> {
    static FILES: Mutex<Option<(PathBuf, Arc<Files>)>> = Mutex::new(None);
    let cache = crate::config::paths::cache_dir().join("phitex");
    let files = {
        let mut cached = FILES.lock().unwrap_or_else(PoisonError::into_inner);
        match cached.as_ref() {
            Some((dir, files)) if dir == &cache => files.clone(),
            _ => {
                let files = files(&cache, "pdflatex").ok()?;
                *cached = Some((cache.clone(), files.clone()));
                files
            }
        }
    };
    let (_, bytes) = files.find_in(name, "tex")?;
    String::from_utf8(bytes.to_vec()).ok()
}

fn files(cache: &Path, engine: &str) -> Result<Arc<Files>, String> {
    let index = index(cache)?;
    let source = Arc::new(Packs {
        index: index.clone(),
        cache: cache.to_path_buf(),
    });
    let files = Arc::new(Files::new(index, source, phitex_shelf::engine(engine)));
    files.on_fetch(Box::new(|fetch| {
        if let Fetch::Failed { name, pack, why } = fetch {
            tracing::warn!(name, pack, why, "Shelf fetch failed");
        }
    }));
    Ok(files)
}

fn font_index(files: &Files) -> Option<FontIndex> {
    let (_, bytes) = files.find(&format!("{TL}{FONT_INDEX}"))?;
    let mut index = FontIndex::from_bytes(&bytes)?;
    for entry in &mut index.entries {
        if !entry.path.starts_with('/') {
            entry.path = Arc::from(format!("{TL}{}", entry.path));
        }
    }
    Some(index)
}

fn project_file(document: &Path, name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        document.join(path)
    };
    (std::fs::metadata(&candidate).is_ok_and(|meta| !meta.is_dir())
        && std::fs::File::open(&candidate).is_ok())
    .then_some(candidate)
}

fn dpx_format(format: DpxFormat) -> &'static str {
    match format {
        DpxFormat::Fontmap => "map",
        DpxFormat::Type1 => "type1",
        DpxFormat::TrueType => "truetype",
        DpxFormat::OpenType => "opentype",
        DpxFormat::Enc => "enc",
        DpxFormat::Tfm => "tfm",
        DpxFormat::Vf => "vf",
        DpxFormat::Sfd => "sfd",
        DpxFormat::Ofm => "ofm",
        DpxFormat::Ovf => "ovf",
        DpxFormat::Cmap => "cmap",
        DpxFormat::Pict => "pict",
        DpxFormat::Tex => "tex",
        DpxFormat::ProgramText => "other text files",
        DpxFormat::ProgramBinary => "other binary files",
        DpxFormat::Pk => "pk",
    }
}

fn dpx_suffix(format: DpxFormat) -> &'static str {
    match format {
        DpxFormat::Fontmap => ".map",
        DpxFormat::Type1 => ".pfb",
        DpxFormat::TrueType => ".ttf",
        DpxFormat::OpenType => ".otf",
        DpxFormat::Enc => ".enc",
        DpxFormat::Tfm => ".tfm",
        DpxFormat::Vf => ".vf",
        DpxFormat::Sfd => ".sfd",
        DpxFormat::Ofm => ".ofm",
        DpxFormat::Ovf => ".ovf",
        DpxFormat::Cmap
        | DpxFormat::Pict
        | DpxFormat::Tex
        | DpxFormat::ProgramText
        | DpxFormat::ProgramBinary
        | DpxFormat::Pk => "",
    }
}
