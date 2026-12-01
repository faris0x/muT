// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The embedded engine, with TeX Live as its file source for now.
//!
//! This is the native host PhiTeX asks for: kpathsea for files and fonts, a
//! file store for formats and records, and a directory sink for outputs. One
//! session is kept per document, so an edit rebuilds incrementally. The Shelf
//! source swaps in behind the same `Host` trait later.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use phitex_kpse::{Format, Kpse};
use phitex_live::host::{Host, Key, Sink, Store};
use phitex_live::session::{Job, Report, Session, Status};
use phitex_tex::{Finder, ToolFinder, ToolSearch};

use super::{BuildReport, BuildRequest, Problem, Severity, TexBackend, TexEngine, TexSource};

const FORMATS: [Format; 8] = [
    Format::Tfm,
    Format::Vf,
    Format::FontMap,
    Format::Type1,
    Format::Enc,
    Format::OpenType,
    Format::TrueType,
    Format::Tex,
];

pub struct PhitexBackend {
    cache: PathBuf,
    source: TexSource,
    active: Option<Active>,
}

struct Active {
    path: PathBuf,
    stem: String,
    out_dir: PathBuf,
    shell_escape: bool,
    engine: TexEngine,
    session: Session,
}

impl Default for PhitexBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PhitexBackend {
    pub fn new() -> Self {
        Self::with_source(TexSource::default())
    }

    pub fn with_source(source: TexSource) -> Self {
        Self::with_cache_and_source(crate::config::paths::cache_dir().join("phitex"), source)
    }

    pub fn with_cache(cache: PathBuf) -> Self {
        Self::with_cache_and_source(cache, TexSource::default())
    }

    pub fn with_cache_and_source(cache: PathBuf, source: TexSource) -> Self {
        Self {
            cache,
            source,
            active: None,
        }
    }

    fn report(&mut self, request: &BuildRequest) -> BuildReport {
        let path = &request.path;
        let text = &request.text;
        let start = Instant::now();
        let recreate = self.active.as_ref().is_none_or(|active| {
            active.path.as_path() != path.as_path()
                || active.shell_escape != request.shell_escape
                || active.engine != request.engine
        });

        if recreate {
            match make_active(
                path,
                text,
                &self.cache,
                self.source,
                request.shell_escape,
                request.engine,
            ) {
                Ok(active) => self.active = Some(active),
                Err(error) => return BuildReport::error(error),
            }
        }

        let Some(active) = self.active.as_mut() else {
            return BuildReport::error("no session");
        };
        active
            .session
            .set_text(phitex_live::tex::chars_owned(text.as_bytes().to_vec()));
        for (file, text) in &request.files {
            active
                .session
                .set_buffer(&file.to_string_lossy(), Some(text));
        }
        // Pick up files changed outside the editor and any included file
        // whose saved bytes moved.
        active.session.reread_all();
        let report = active.session.build();
        if !report.format_failed && report.out.errors.is_empty() {
            if let Some(gz) = active.session.synctex_now() {
                let _ = active.session.put_synctex(&gz);
            }
        }
        to_build_report(&report, path, &active.out_dir, &active.stem, start)
    }
}

impl TexBackend for PhitexBackend {
    fn build(&mut self, request: &BuildRequest) -> BuildReport {
        self.report(request)
    }
}

fn make_active(
    path: &Path,
    text: &str,
    cache: &Path,
    source: TexSource,
    shell_escape: bool,
    engine_kind: TexEngine,
) -> Result<Active, String> {
    if engine_kind == TexEngine::XeLatex && source == TexSource::TexLive {
        return Err(
            "XeLaTeX currently uses the Shelf file source; set files = \"shelf\" in the config"
                .to_string(),
        );
    }
    let engine = phitex_live::tex::engine(engine_kind.name())?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("document")
        .to_string();
    let out_dir = cache.join("out").join(safe(&stem));
    std::fs::create_dir_all(&out_dir).map_err(|error| error.to_string())?;

    let job = Job {
        engine,
        ini: false,
        etex: false,
        file: path.file_name().map_or_else(
            || "document.tex".to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        path: path.to_path_buf(),
        jobname: stem.clone(),
        out_dir: out_dir.clone(),
        threads: None,
        spec: None,
        wait_long: true,
        node_records: false,
        synctex: true,
        origins: false,
        recorder: false,
        shell_escape,
        pdf_date: now_seconds(),
        fixpoint: true,
        cache_limit: None,
        edit_diagnostics: true,
        inputs: Vec::new(),
    };

    let document_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let host: Arc<dyn Host> = match source {
        TexSource::Shelf => Arc::new(super::shelf_source::ShelfMachine::new(document_dir, cache)?),
        TexSource::TexLive => Arc::new(Machine::new(document_dir)?),
    };
    let store = Arc::new(FileStore::new(cache.join("store"))) as Arc<dyn Store>;
    let sink = Arc::new(BuildSink::new(out_dir.clone())) as Arc<dyn Sink>;
    let status = Arc::new(Status::default());

    let chars = phitex_live::tex::chars_owned(text.as_bytes().to_vec());
    let session = Session::new(job, Arc::from(chars), host, Some(store), sink, status);

    Ok(Active {
        path: path.to_path_buf(),
        stem,
        out_dir,
        shell_escape,
        engine: engine_kind,
        session,
    })
}

fn to_build_report(
    report: &Report,
    path: &Path,
    out_dir: &Path,
    stem: &str,
    start: Instant,
) -> BuildReport {
    let mut problems = Vec::new();
    for diagnostic in &report.diagnostics {
        let severity = match diagnostic.severity {
            phitex_tex::Severity::Error => Severity::Error,
            phitex_tex::Severity::Warning | phitex_tex::Severity::Diagnostic => Severity::Warning,
        };
        let mut message = diagnostic.message.clone();
        if !diagnostic.file.is_empty() && diagnostic.file != path.to_string_lossy() {
            message = format!("{}: {message}", diagnostic.file);
        }
        let problem_path = if diagnostic.file.is_empty() {
            None
        } else {
            let file = PathBuf::from(&diagnostic.file);
            Some(if file.is_absolute() {
                file
            } else {
                path.parent().unwrap_or_else(|| Path::new(".")).join(file)
            })
        };
        problems.push(Problem {
            line: diagnostic.line.saturating_sub(1),
            severity,
            message,
            path: problem_path,
        });
    }
    for error in &report.out.errors {
        problems.push(Problem {
            line: 0,
            severity: Severity::Error,
            message: error.clone(),
            path: None,
        });
    }
    for warning in &report.warnings {
        problems.push(Problem {
            line: 0,
            severity: Severity::Warning,
            message: warning.clone(),
            path: None,
        });
    }

    let success = !report.format_failed && report.out.errors.is_empty();
    let pdf = if report.out.pdf.is_empty() {
        None
    } else {
        let path = out_dir.join(format!("{stem}.pdf"));
        std::fs::write(&path, report.out.pdf.as_slice()).ok();
        Some(path)
    };

    let mut log: Vec<String> = report.out.log.lines().map(str::to_string).collect();
    if log.is_empty() {
        log.extend(report.out.errors.iter().cloned());
    }

    let synctex = success.then(|| out_dir.join(format!("{stem}.synctex.gz")));
    BuildReport {
        success,
        pdf,
        synctex,
        problems,
        log,
        elapsed: if report.wall.is_zero() {
            start.elapsed()
        } else {
            report.wall
        },
    }
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
}

/// Runs `\write18` commands in a scratch directory. Only reachable when the
/// project sets `shell_escape = true`; minted needs it.
struct ProcessShell {
    root: PathBuf,
    next: std::sync::atomic::AtomicU64,
    env: Vec<(String, String)>,
}

impl ProcessShell {
    fn new() -> Self {
        Self {
            root: crate::config::paths::cache_dir().join("shell"),
            next: std::sync::atomic::AtomicU64::new(0),
            env: texlive_environment(),
        }
    }
}

/// Scripts run by `\write18` expect the variables a TeX Live binary gives
/// them. latexminted refuses to start without `SELFAUTOLOC` and friends.
fn texlive_environment() -> Vec<(String, String)> {
    const KEYS: [&str; 7] = [
        "SELFAUTOLOC",
        "SELFAUTODIR",
        "SELFAUTOPARENT",
        "TEXMFDIST",
        "TEXMFVAR",
        "TEXMFCONFIG",
        "TEXMFHOME",
    ];
    let mut vars = Vec::new();
    for key in KEYS {
        if let Some(value) = std::env::var_os(key) {
            vars.push((key.to_string(), value.to_string_lossy().into_owned()));
            continue;
        }
        let Ok(output) = Command::new("kpsewhich")
            .arg(format!("--var-value={key}"))
            .output()
        else {
            continue;
        };
        let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() && !value.is_empty() {
            vars.push((key.to_string(), value));
        }
    }
    vars
}

impl phitex_tex::ShellHook for ProcessShell {
    fn run(&self, command: &str, files: &[(String, Arc<[u8]>)]) -> phitex_tex::ShellRan {
        use std::sync::atomic::Ordering;

        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let directory = self.root.join(format!("{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        if let Err(error) = std::fs::create_dir_all(&directory) {
            return phitex_tex::ShellRan {
                status: 127 << 8,
                why: format!("cannot create {}: {error}", directory.display()),
                ..phitex_tex::ShellRan::default()
            };
        }

        let mut given: Vec<(String, Vec<u8>)> = Vec::with_capacity(files.len());
        for (name, bytes) in files {
            let path = directory.join(name);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, bytes);
            given.push((name.clone(), bytes.to_vec()));
        }

        let output = Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&directory)
            .envs(
                self.env
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )
            .output();

        let mut ran = phitex_tex::ShellRan::default();
        match output {
            Ok(output) => {
                ran.status = output.status.code().map_or(127 << 8, |code| code << 8);
                ran.stdout = output.stdout;
                if !output.status.success() {
                    tracing::warn!(
                        command,
                        status = %output.status,
                        stderr = %String::from_utf8_lossy(&output.stderr),
                        "shell command failed"
                    );
                }
            }
            Err(error) => {
                ran.status = 127 << 8;
                ran.why = error.to_string();
            }
        }

        if ran.why.is_empty() {
            let mut produced = Vec::new();
            collect_files(&directory, &directory, &mut produced);
            produced.sort();
            for (name, bytes) in produced {
                let unchanged = given
                    .iter()
                    .any(|(old_name, old)| *old_name == name && *old == bytes);
                if !unchanged {
                    ran.wrote.push((name, bytes));
                }
            }
            for (name, _) in &given {
                if !directory.join(name).exists() {
                    ran.removed.push(name.clone());
                }
            }
        }

        let _ = std::fs::remove_dir_all(&directory);
        ran
    }
}

fn collect_files(root: &Path, directory: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(read) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            collect_files(root, &path, out);
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let name = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((name, bytes));
    }
}

/// A process-backed `\write18` runner for hosts that opt in.
pub(crate) fn process_shell_hook(job: &Job) -> Option<Arc<dyn phitex_tex::ShellHook>> {
    job.shell_escape
        .then(|| Arc::new(ProcessShell::new()) as Arc<dyn phitex_tex::ShellHook>)
}

struct Machine {
    tree: Arc<Tree>,
    format_tree: Arc<Tree>,
}

impl Machine {
    fn new(document_dir: &Path) -> Result<Self, String> {
        let engine = phitex_live::tex::engine("pdflatex")?;
        let tree = Arc::new(Tree::open(&engine, document_dir));
        let format_tree = Arc::new(Tree::open_format(&engine));
        if format_tree.input(engine.ini).is_none() {
            return Err(format!("can't find {} (kpathsea)", engine.ini));
        }
        Ok(Self { tree, format_tree })
    }
}

impl Host for Machine {
    fn locate(&self, name: &str) -> Option<PathBuf> {
        self.tree.input(name)
    }

    fn locate_font(&self, name: &str) -> Option<PathBuf> {
        self.tree.font(name)
    }

    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }

    fn has_format_file(&self, name: &str) -> bool {
        self.format_tree.input(name).is_some()
    }

    fn format_finder(&self) -> Option<Finder> {
        let tree = self.format_tree.clone();
        Some(Arc::new(move |name: &str| {
            let path = tree.find(name)?;
            let bytes = std::fs::read(&path).ok()?;
            Some((path.to_string_lossy().into_owned(), bytes))
        }))
    }

    fn content_key(&self) -> Option<phitex_tex::ContentKey> {
        let tree = self.format_tree.clone();
        Some(Arc::new(move |name: &str| {
            let path = tree.find(name)?.to_string_lossy().into_owned();
            let key = phitex_tex::file_stat_key(&path);
            (!key.is_empty()).then_some((path, key))
        }))
    }

    fn tool_finder(&self) -> Option<ToolFinder> {
        let tree = self.tree.clone();
        Some(Arc::new(move |search: ToolSearch, name: &str| {
            let path = tree.tool_input(search, name)?;
            let bytes = std::fs::read(&path).ok()?;
            Some((path.to_string_lossy().into_owned(), bytes))
        }))
    }

    fn shell_hook(&self, job: &Job) -> Option<Arc<dyn phitex_tex::ShellHook>> {
        process_shell_hook(job)
    }
}

/// kpathsea as one program of TeX Live.
struct Tree {
    kpse: Mutex<Kpse>,
    glyph: Mutex<Option<(u32, Option<String>)>>,
}

impl Tree {
    fn open(engine: &phitex_live::tex::Engine, document_dir: &Path) -> Self {
        Self::with(engine, false, Some(document_dir))
    }

    fn open_format(engine: &phitex_live::tex::Engine) -> Self {
        Self::with(engine, true, None)
    }

    fn with(engine: &phitex_live::tex::Engine, format: bool, document_dir: Option<&Path>) -> Self {
        let mut kpse = kpse(engine.name, engine.kpse_engine);
        if format {
            for format in FORMATS {
                kpse.drop_cwd(format);
            }
        }
        if let Some(dir) = document_dir {
            let prefix = format!("{}//", dir.display());
            for var in ["TEXINPUTS", "BIBINPUTS", "BSTINPUTS"] {
                let old = kpse
                    .var_value(var)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default();
                kpse.set_var(var, &format!("{prefix}:{old}"));
            }
        }
        Self {
            kpse: Mutex::new(kpse),
            glyph: Mutex::new(None),
        }
    }

    fn find(&self, key: &str) -> Option<PathBuf> {
        match phitex_tex::font_name(key) {
            Some(name) => self.font(name),
            None => self.input(key),
        }
    }

    fn input(&self, name: &str) -> Option<PathBuf> {
        let mut kpse = self.kpse.lock().unwrap_or_else(PoisonError::into_inner);
        kpse.find_file(name.as_bytes(), Format::Tex, false)
            .map(|bytes| phitex_kpse::path_of(&bytes).to_path_buf())
    }

    fn font(&self, name: &str) -> Option<PathBuf> {
        if let Some((font, dpi)) = phitex_kpse::pk_name(name) {
            return self.pk(font, dpi, phitex_kpse::pk_settings(name));
        }
        let ext = Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("");
        let format = match ext.to_ascii_lowercase().as_str() {
            "tfm" => Format::Tfm,
            "vf" => Format::Vf,
            "map" => Format::FontMap,
            "pfb" | "pfa" => Format::Type1,
            "enc" => Format::Enc,
            "otf" => Format::OpenType,
            "ttf" | "ttc" => Format::TrueType,
            _ => Format::Tex,
        };
        let mut kpse = self.kpse.lock().unwrap_or_else(PoisonError::into_inner);
        kpse.find_file(name.as_bytes(), format, false)
            .map(|bytes| phitex_kpse::path_of(&bytes).to_path_buf())
    }

    fn pk(&self, font: &str, dpi: u32, glyph: Option<(u32, Option<&str>)>) -> Option<PathBuf> {
        let mut kpse = self.kpse.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((bdpi, mode)) = glyph {
            let mut current = self.glyph.lock().unwrap_or_else(PoisonError::into_inner);
            let want = (bdpi, mode.map(str::to_string));
            if current.as_ref() != Some(&want) {
                kpse.init_prog(bdpi, mode.map(str::as_bytes));
                *current = Some(want);
            }
        }
        kpse.find_pk(font.as_bytes(), dpi)
            .map(|(path, _)| phitex_kpse::path_of(&path).to_path_buf())
    }

    fn tool_input(&self, search: ToolSearch, name: &str) -> Option<PathBuf> {
        let format = match search {
            ToolSearch::BibStyle => Format::Bst,
            ToolSearch::BibData => Format::Bib,
            ToolSearch::IndexStyle => Format::Ist,
            _ => return None,
        };
        let mut kpse = self.kpse.lock().unwrap_or_else(PoisonError::into_inner);
        kpse.find_file(name.as_bytes(), format, false)
            .map(|bytes| phitex_kpse::path_of(&bytes).to_path_buf())
    }
}

fn kpse(progname: &str, engine: &str) -> Kpse {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|path| path.canonicalize().ok());
    let own = exe
        .as_ref()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    if let Some(dir) = &own {
        let mut candidate = Kpse::new(dir, progname, engine);
        if candidate.var_value("TEXMF").is_some() {
            return candidate;
        }
    }
    let tex_dir = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(format!("tex{}", std::env::consts::EXE_SUFFIX)))
            .filter_map(|path| path.canonicalize().ok())
            .find(|path| path.is_file() && Some(path) != exe.as_ref())
            .and_then(|path| path.parent().map(Path::to_path_buf))
    });
    let dir = tex_dir.or(own).unwrap_or_else(|| PathBuf::from("/usr/bin"));
    Kpse::new(&dir, progname, engine)
}

struct FileStore {
    root: PathBuf,
}

impl FileStore {
    fn new(root: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(root.join("doc"));
        let _ = std::fs::create_dir_all(root.join("format"));
        let _ = std::fs::create_dir_all(root.join("formats"));
        Self { root }
    }

    fn path(&self, key: Key<'_>) -> PathBuf {
        match key {
            Key::Doc(name) => self.root.join("doc").join(safe(name)),
            Key::Format(name, kind) => self.root.join("format").join(safe(name)).join(safe(kind)),
        }
    }

    fn format_paths(&self, name: &str) -> (PathBuf, PathBuf) {
        (
            self.root
                .join("formats")
                .join(format!("{}.key", safe(name))),
            self.root
                .join("formats")
                .join(format!("{}.bin", safe(name))),
        )
    }
}

impl Store for FileStore {
    fn get(&self, key: Key<'_>) -> Option<Vec<u8>> {
        std::fs::read(self.path(key)).ok()
    }

    fn put(&self, key: Key<'_>, bytes: &[u8]) {
        write_atomic(&self.path(key), bytes);
    }

    fn put_durable(&self, key: Key<'_>, bytes: &[u8]) {
        write_atomic(&self.path(key), bytes);
    }

    fn format(&self, name: &str) -> Option<([u8; 32], Vec<u8>)> {
        let (key_path, bytes_path) = self.format_paths(name);
        let key = std::fs::read(key_path).ok()?;
        let bytes = std::fs::read(bytes_path).ok()?;
        Some((key.try_into().ok()?, bytes))
    }

    fn put_format(&self, name: &str, key: &[u8; 32], bytes: &[u8]) {
        let (key_path, bytes_path) = self.format_paths(name);
        write_atomic(&key_path, key);
        write_atomic(&bytes_path, bytes);
    }
}

struct BuildSink {
    dir: PathBuf,
}

impl BuildSink {
    fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let path = self.dir.join(safe(name));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(path)
    }
}

impl Sink for BuildSink {
    fn begin(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|error| error.to_string())
    }

    fn put(&self, name: &str, bytes: &[u8], _hash: u64) -> Result<PathBuf, String> {
        self.write(name, bytes)
    }

    fn put_main(&self, name: &str, bytes: &Arc<Vec<u8>>, _hash: u64) -> Result<PathBuf, String> {
        self.write(name, bytes.as_slice())
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.write(name, bytes).map(|_| ())
    }

    fn dir_of(&self, name: &str) -> Result<(), String> {
        let path = self.dir.join(safe(name));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn remove(&self, name: &str) {
        let _ = std::fs::remove_file(self.dir.join(safe(name)));
    }

    fn get(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.dir.join(safe(name))).ok()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(safe(name))
    }

    fn here(&self) -> PathBuf {
        self.dir.clone()
    }
}

fn safe(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn write_atomic(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temp = path.with_extension("tmp");
    if std::fs::write(&temp, bytes).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}
