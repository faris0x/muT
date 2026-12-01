// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The embedded engine: Shelf for TeX's files, a file store for formats and
//! records, and a directory sink for outputs. One session is kept per
//! document, so an edit rebuilds incrementally. No TeX installation and no
//! kpathsea are involved.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use phitex_live::host::{Host, Key, Sink, Store};
use phitex_live::session::{Job, Report, Session, Status};

use super::{BuildReport, BuildRequest, Problem, Severity, TexBackend, TexEngine};

/// Bumped when the engine's on-disk records change shape or meaning. The app
/// version is part of the key as well, so an upgrade cannot reuse glyph or
/// format records from an older engine.
const CACHE_SCHEMA: &str = "phitex-cache-2";

pub struct PhitexBackend {
    cache: PathBuf,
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
        Self::with_cache(crate::config::paths::cache_dir().join("phitex"))
    }

    pub fn with_cache(cache: PathBuf) -> Self {
        prepare_cache(&cache);
        Self {
            cache,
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

fn prepare_cache(cache: &Path) {
    let marker = cache.join(".cache-version");
    let wanted = format!("{}:{CACHE_SCHEMA}", env!("CARGO_PKG_VERSION"));
    if std::fs::read_to_string(&marker).is_ok_and(|current| current.trim() == wanted) {
        return;
    }
    let _ = std::fs::remove_dir_all(cache.join("out"));
    let _ = std::fs::remove_dir_all(cache.join("store"));
    let _ = std::fs::create_dir_all(cache);
    let _ = std::fs::write(&marker, wanted);
}

fn make_active(
    path: &Path,
    text: &str,
    cache: &Path,
    shell_escape: bool,
    engine_kind: TexEngine,
) -> Result<Active, String> {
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
    let host: Arc<dyn Host> =
        Arc::new(super::shelf_source::ShelfMachine::new(document_dir, cache)?);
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
            env: shell_environment(),
        }
    }
}

/// latexminted looks for the TeX Live layout through `SELFAUTO*`. Derive the
/// values from the executable itself, so shell escape still works with an
/// installed TeX Live while the editor needs no TeX installation.
fn shell_environment() -> Vec<(String, String)> {
    let Some(path) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    let Some(directory) =
        std::env::split_paths(&path).find(|directory| directory.join("latexminted").is_file())
    else {
        return Vec::new();
    };
    let Ok(real) = std::fs::canonicalize(directory.join("latexminted")) else {
        return Vec::new();
    };
    if !real.to_string_lossy().contains("/texmf-dist/") {
        return Vec::new();
    }
    let loc = directory.to_string_lossy().into_owned();
    let dir = directory
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parent = directory
        .parent()
        .and_then(Path::parent)
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    vec![
        ("SELFAUTOLOC".to_string(), loc),
        ("SELFAUTODIR".to_string(), dir),
        ("SELFAUTOPARENT".to_string(), parent),
    ]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_cache_is_cleared() {
        let dir = std::env::temp_dir().join(format!("mut-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::create_dir_all(dir.join("store")).unwrap();
        std::fs::write(dir.join("out/old.pdf"), b"old").unwrap();
        std::fs::write(dir.join(".cache-version"), "old").unwrap();
        prepare_cache(&dir);
        assert!(!dir.join("out").exists());
        assert!(!dir.join("store").exists());
        assert!(dir.join(".cache-version").is_file());
        let _ = std::fs::remove_dir_all(dir);
    }
}
