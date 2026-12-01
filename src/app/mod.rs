// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Application shell: state, event loop and key dispatch.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use color_eyre::Result;
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

use crate::commands::{self, Category, CommandSpec, Keymap, REGISTRY};
use crate::config::Config;
use crate::doc::buffer::Buffer;
use crate::doc::complete;
use crate::doc::cursor::Cursor;
use crate::doc::history::{Edit, Group, History, Transaction};
use crate::doc::outline::{self, OutlineItem};
use crate::doc::pair;
use crate::doc::search;
use crate::doc::text;
use crate::doc::wrap::WrapMap;
use crate::fs::fileops::{self, FileDialogState, FileMode};
use crate::fs::recovery::{self, Snapshot};
use crate::fs::save;
use crate::fs::session::{self, SavedCursor, Session};
use crate::fs::workspace::Workspace;
use crate::git;
use crate::pdf;
use crate::term;
use crate::term::kitty;
use crate::tex::index::CompletionIndex;
use crate::tex::{BuildReport, BuildRequest, Problem, Severity, TexBackend};
use crate::ui;
use crate::ui::card;
use crate::ui::syntax::SyntaxCache;
use crate::ui::theme::{self, Theme};

const POLL_TIMEOUT: Duration = Duration::from_millis(50);
/// Short wait while a raster request is in flight, so a page turn is not
/// quantised to the idle poll interval.
const RASTER_POLL_TIMEOUT: Duration = Duration::from_millis(3);
const MESSAGE_TIME: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptAction {
    Find,
    ReplaceQuery,
    ReplaceWhole,
    FileFilter,
}

pub struct PaletteState {
    pub input: String,
    pub selected: usize,
    pub entries: Vec<&'static CommandSpec>,
}

#[derive(Debug, Default)]
pub struct HelpState {
    pub scroll: usize,
}

#[derive(Debug, Default)]
pub struct LicenseState {
    pub full: bool,
    pub scroll: usize,
}

#[derive(Debug, Default)]
pub struct SettingsState {
    pub tab: usize,
    pub scroll: usize,
    /// The selected row on the Editor and Build tabs.
    pub field: usize,
    /// The selected command on the Keys tab.
    pub selected: usize,
    /// A command id waiting for the next chord.
    pub capture: Option<String>,
}

pub struct TextView {
    pub title: String,
    pub lines: Vec<String>,
    pub scroll: usize,
    pub diff: bool,
}

pub struct CommitState {
    pub repo: PathBuf,
    pub message: String,
    pub files: Vec<git::FileStatus>,
}

#[derive(Debug, Default)]
pub struct BufferListState {
    pub selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirtyAction {
    Close,
    Quit,
}

#[derive(Debug)]
pub struct ReplaceState {
    pub query: String,
    pub replacement: String,
    pub next: Option<usize>,
    pub origin: usize,
    pub replaced: usize,
}

pub struct RecoveryState {
    pub entries: Vec<Snapshot>,
    pub selected: usize,
}

#[derive(Debug)]
pub struct DirtyState {
    pub action: DirtyAction,
    pub subject: String,
    pub detail: String,
    pub selected: usize,
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    Overwrite(PathBuf),
    Delete(PathBuf),
    Rename { from: PathBuf, to: PathBuf },
}

#[derive(Debug, Clone)]
pub struct ConfirmState {
    pub action: ConfirmAction,
    pub subject: String,
    pub detail: String,
    pub return_to: Option<FileDialogState>,
}

pub enum Overlay {
    Palette(PaletteState),
    Help(HelpState),
    Text(TextView),
    Commit(CommitState),
    License(LicenseState),
    Settings(SettingsState),
    ResetKeys,
    FileDialog(FileDialogState),
    Confirm(ConfirmState),
    Buffers(BufferListState),
    Dirty(DirtyState),
    Recovery(RecoveryState),
    Replace(ReplaceState),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editor,
    Inspector,
}

/// The live completion popup: what is being completed and the filtered items.
pub struct BufferInfo {
    pub name: String,
    pub modified: bool,
    pub active: bool,
}

pub struct CompletionState {
    pub context: complete::Context,
    pub items: Vec<complete::Item>,
    pub selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Problems,
    Log,
    Preview,
    Files,
    Outline,
    Git,
}

pub struct Inspector {
    pub open: bool,
    pub tab: InspectorTab,
    pub selected: usize,
    pub outline_selected: usize,
    pub git_selected: usize,
    pub log_scroll: usize,
    /// Fraction of the window width taken by the inspector.
    pub split: f32,
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            open: false,
            tab: InspectorTab::Log,
            selected: 0,
            outline_selected: 0,
            git_selected: 0,
            log_scroll: 0,
            split: 0.38,
        }
    }
}

/// Two image ids alternate so a new page can be placed above the old one
/// before the old one is removed.
const PREVIEW_IDS: [u32; 2] = [100, 102];
/// The editor's image viewer owns this graphics id.
const IMAGE_ID: u32 = 104;
/// The typeset About logo.
const LOGO_ID: u32 = 106;
/// Pages kept warm on either side of the current one.
const PREFETCH_PAGES: usize = 5;
/// The fit-page upload is rendered at this multiple of the pane's pixel width.
/// One means one source pixel per device pixel: Kitty does not resample the
/// text, and thin strokes keep their weight instead of turning grey.
const PROXY_OVERSAMPLE: u32 = 1;
/// The widest raster a zoomed crop may ask for. Beyond this the crop is
/// upscaled, which keeps the soft look instead of turning into a 600 dpi
/// image the moment the zoom leaves 1.0.
const MAX_CROP_WIDTH: u32 = 4096;

/// What resolution a raster request asks for.
///
/// Both variants render at display density: one source pixel per device
/// pixel. `Width` is fit-page, `Crop` is a zoomed page rendered at the crop's
/// on-screen width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterScale {
    Width(u32),
    Crop(u32),
}

pub struct PreviewImage {
    pub png: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    pub page_width: f32,
    pub page_height: f32,
    pub page: usize,
    pub scale: RasterScale,
    pub night: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ImagePlacement {
    cells: (u16, u16),
    at: (u16, u16),
}

struct ImageFrame {
    rgba: Arc<Vec<u8>>,
    delay: Duration,
}

/// An image opened in the editor pane. JPEG, GIF and the rest are decoded
/// here; Kitty only receives raw RGBA or PNG.
pub struct ImageView {
    pub path: PathBuf,
    pub name: String,
    pub width: u32,
    pub height: u32,
    frames: Vec<ImageFrame>,
    frame: usize,
    next_frame: Option<Instant>,
    uploaded_frame: Option<usize>,
    placement: Option<ImagePlacement>,
}

pub struct Preview {
    pub pages: usize,
    pub page: usize,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub pdf: Option<Arc<Vec<u8>>>,
    pub image: Option<Arc<PreviewImage>>,
    pub error: Option<String>,
    pub night: bool,
    pub hash: u64,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            pages: 0,
            page: 0,
            zoom: 1.0,
            pan: (0.5, 0.0),
            pdf: None,
            image: None,
            error: None,
            night: false,
            hash: 0,
        }
    }
}

enum GitRequest {
    Status(PathBuf),
    Gutter {
        root: PathBuf,
        path: PathBuf,
    },
    Diff {
        root: PathBuf,
        path: PathBuf,
        untracked: bool,
    },
    Log {
        root: PathBuf,
        path: Option<PathBuf>,
    },
    Blame {
        root: PathBuf,
        path: PathBuf,
    },
    Stage {
        root: PathBuf,
        path: PathBuf,
    },
    StageAll(PathBuf),
    Unstage {
        root: PathBuf,
        path: PathBuf,
    },
    Commit {
        root: PathBuf,
        message: String,
    },
}

enum GitReply {
    Status(Result<git::Status, String>),
    Gutter(PathBuf, Result<HashMap<usize, char>, String>),
    Text(String, Result<Vec<String>, String>),
    Done(Result<String, String>),
}

struct RasterRequest {
    id: u64,
    pdf: Arc<Vec<u8>>,
    hash: u64,
    page: usize,
    scale: RasterScale,
    night: bool,
    prefetch: bool,
}

struct RasterResult {
    id: u64,
    hash: u64,
    page: usize,
    scale: RasterScale,
    night: bool,
    prefetch: bool,
    rendered: Result<pdf::RenderedPage, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreviewUpload {
    hash: u64,
    page: usize,
    scale: RasterScale,
    night: bool,
    length: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreviewPlacement {
    upload: PreviewUpload,
    source: (u32, u32, u32, u32),
    cells: (u16, u16),
    at: (u16, u16),
}

#[derive(Debug, Clone)]
pub enum BuildState {
    Idle,
    Building {
        started: Instant,
    },
    Ok {
        elapsed: Duration,
        pdf: Option<PathBuf>,
    },
    Failed {
        elapsed: Duration,
        errors: usize,
    },
}

#[derive(Debug, Clone)]
pub struct Prompt {
    pub label: &'static str,
    pub input: String,
    pub action: PromptAction,
    pub query: String,
    /// The first typed character replaces the prefilled input.
    pub select_all: bool,
}

/// An open buffer that is not the active one. The active document lives in
/// the App's own fields so the editor code keeps a short path.
struct OpenDocument {
    buffer: Buffer,
    cursor: Cursor,
    scroll: usize,
    anchor: Option<Cursor>,
    goal: Option<usize>,
    history: History,
    stamp: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupStep {
    Offer,
    Name,
    Email,
    Busy,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupCard {
    pub step: SetupStep,
    pub name: String,
    pub email: String,
    pub git: crate::git::GitState,
    pub root: PathBuf,
}

#[allow(clippy::struct_excessive_bools)]
pub struct App {
    pub running: bool,
    pub dirty: bool,
    pub buffer: Buffer,
    pub cursor: Cursor,
    pub scroll: usize,
    pub wrap: WrapMap,
    pub history: History,
    pub width: u16,
    pub height: u16,
    pub config: Config,
    pub keymap: Keymap,
    pub theme: Theme,
    pub syntax: SyntaxCache,
    pub completion: Option<CompletionState>,
    pub completion_index: Arc<CompletionIndex>,
    completion_rx: Option<Receiver<CompletionIndex>>,
    completion_due: Option<Instant>,
    /// A context the user closed with Esc; it stays shut until the next edit.
    completion_dismissed: Option<complete::Context>,
    /// Character offsets still to visit after an accepted template.
    tab_stops: Vec<usize>,
    pub inspector: Inspector,
    pub focus: Focus,
    pub build: BuildState,
    pub problems: Vec<Problem>,
    pub project: Option<crate::project::Project>,
    pub setup: Option<SetupCard>,
    project_problems: Vec<Problem>,
    build_problems: Vec<Problem>,
    project_due: Option<Instant>,
    setup_shown: bool,
    setup_rx: Option<Receiver<Result<(), String>>>,
    pub build_log: Vec<String>,
    pub preview: Preview,
    pub image: Option<ImageView>,
    pub logo: Option<Arc<crate::ui::logo::Logo>>,
    pub logo_pending: bool,
    logo_rx: Option<Receiver<Option<Arc<crate::ui::logo::Logo>>>>,
    logo_placed: bool,
    logo_placement: Option<ImagePlacement>,
    pub synctex: Option<crate::tex::synctex::SyncTex>,
    pub workspace: Workspace,
    pub outline: Vec<OutlineItem>,
    pub git_status: Option<git::Status>,
    pub git_gutter: HashMap<usize, char>,
    raster_tx: Option<Sender<RasterRequest>>,
    prefetch_tx: Option<Sender<RasterRequest>>,
    raster_rx: Receiver<RasterResult>,
    prefetch_key: Option<(u64, usize, bool, u32)>,
    raster_pending: bool,
    raster_seq: u64,
    raster_wait: u64,
    buffers: Vec<OpenDocument>,
    active_stamp: Option<SystemTime>,
    last_disk_check: Instant,
    persist: bool,
    preview_placement: Option<PreviewPlacement>,
    preview_uploaded: Option<PreviewUpload>,
    preview_active: usize,
    preview_reset: bool,
    preview_due: Option<Instant>,
    /// The preview is pulled off the screen while the split is moving.
    pub preview_hidden: bool,
    image_reset: bool,
    build_tx: Option<Sender<BuildRequest>>,
    build_rx: Receiver<BuildReport>,
    git_tx: Option<Sender<GitRequest>>,
    git_rx: Receiver<GitReply>,
    git_root: Option<PathBuf>,
    build_due: Option<Instant>,
    build_manual: bool,
    anchor: Option<Cursor>,
    goal: Option<usize>,
    message: Option<(String, Instant)>,
    clipboard: String,
    prompt: Option<Prompt>,
    overlay: Option<Overlay>,
    untitled_seq: u32,
    pending_close: bool,
    pending_quit: bool,
    recovery_due: Option<Instant>,
    auto_save_due: Option<Instant>,
    backed_up: HashSet<PathBuf>,
    recovered_ids: HashSet<u64>,
    recovery_checked: bool,
    last_search: String,
}

impl App {
    pub fn new(target: Option<PathBuf>) -> Self {
        let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
        let target = target.or_else(|| std::env::current_dir().ok());
        Self::with_session(target, width, height, Config::load(), true, true)
    }

    pub fn with_size(target: Option<PathBuf>, width: u16, height: u16) -> Self {
        Self::with_config(target, width, height, Config::default())
    }

    pub fn with_config(target: Option<PathBuf>, width: u16, height: u16, config: Config) -> Self {
        Self::with_session(target, width, height, config, false, false)
    }

    #[allow(clippy::too_many_lines)]
    fn with_session(
        target: Option<PathBuf>,
        width: u16,
        height: u16,
        config: Config,
        restore: bool,
        persist: bool,
    ) -> Self {
        let target = target.map(|path| path.canonicalize().unwrap_or(path));
        let mut buffer = Buffer::new();
        let mut message = None;
        let target_path = target.clone();
        let mut image_target = None;

        if let Some(path) = target {
            if path.is_file() && is_image(&path) {
                image_target = Some(path);
            } else {
                let file = if path.is_dir() {
                    project_root_for(&path)
                        .and_then(|root| {
                            crate::project::load_manifest(&root)
                                .ok()
                                .map(|manifest| root.join(manifest.default))
                        })
                        .filter(|entry| entry.is_file())
                        .or_else(|| Workspace::discover(&path).root_file().map(PathBuf::from))
                } else {
                    Some(path)
                };
                match file {
                    Some(file) => match Buffer::load(&file) {
                        Ok(loaded) => buffer = loaded,
                        Err(error) => {
                            message = Some((
                                format!("Cannot open {}: {error}", file.display()),
                                Instant::now() + MESSAGE_TIME,
                            ));
                            tracing::warn!(%error, path = %file.display(), "open failed");
                        }
                    },
                    None => {
                        message = Some((
                            "No LaTeX root found in that directory".to_string(),
                            Instant::now() + MESSAGE_TIME,
                        ));
                    }
                }
            }
        }

        let keymap = config.keymap();
        let theme = theme::by_name(&config.theme.name);
        let syntax = SyntaxCache::new(&config.theme.name);

        let (request_tx, report_rx) = spawn_build_worker();
        let (raster_tx, prefetch_tx, raster_rx) = spawn_raster_worker();
        let (git_tx, git_rx) = spawn_git_worker();
        let mut app = Self {
            running: true,
            dirty: true,
            buffer,
            cursor: Cursor::new(),
            scroll: 0,
            wrap: WrapMap::build(&Buffer::new(), 1, config.editor.tab_width),
            history: History::new(),
            width,
            height,
            config,
            keymap,
            theme,
            syntax,
            completion: None,
            completion_index: Arc::new(CompletionIndex::baseline()),
            completion_rx: None,
            completion_due: None,
            completion_dismissed: None,
            tab_stops: Vec::new(),
            inspector: Inspector::default(),
            focus: Focus::Editor,
            build: BuildState::Idle,
            problems: Vec::new(),
            project: None,
            setup: None,
            project_problems: Vec::new(),
            build_problems: Vec::new(),
            project_due: None,
            setup_shown: false,
            setup_rx: None,
            build_log: Vec::new(),
            preview: Preview::default(),
            image: None,
            logo: None,
            logo_pending: false,
            logo_rx: None,
            logo_placed: false,
            logo_placement: None,
            synctex: None,
            workspace: Workspace::default(),
            outline: Vec::new(),
            git_status: None,
            git_gutter: HashMap::new(),
            raster_tx: Some(raster_tx),
            prefetch_tx: Some(prefetch_tx),
            raster_rx,
            prefetch_key: None,
            raster_pending: false,
            raster_seq: 0,
            raster_wait: 0,
            buffers: Vec::new(),
            active_stamp: None,
            last_disk_check: Instant::now(),
            persist,
            preview_placement: None,
            preview_uploaded: None,
            preview_active: 0,
            preview_reset: false,
            preview_due: None,
            preview_hidden: false,
            image_reset: false,
            build_tx: Some(request_tx),
            build_rx: report_rx,
            git_tx: Some(git_tx),
            git_rx,
            git_root: None,
            build_due: None,
            build_manual: false,
            anchor: None,
            goal: None,
            message,
            clipboard: String::new(),
            prompt: None,
            overlay: None,
            untitled_seq: 0,
            pending_close: false,
            pending_quit: false,
            recovery_due: None,
            auto_save_due: None,
            backed_up: HashSet::new(),
            recovered_ids: HashSet::new(),
            recovery_checked: false,
            last_search: String::new(),
        };
        app.history.mark_saved();
        app.rebuild_wrap();
        app.prepare();
        if let Some(path) = &image_target {
            app.open_image(path);
        }
        app.restore_workspace(target_path.as_deref(), restore);
        app.check_recovery();
        app.request_completion_index();
        app.request_logo();
        if persist && kitty::available() && !kitty::force_ltr_enabled() {
            app.set_message("Kitty reverses RTL text twice: add `force_ltr yes` to kitty.conf");
        }
        app
    }

    pub fn run(&mut self) -> Result<()> {
        let (guard, mut tui) = term::TerminalGuard::enter()?;
        let outcome = self.event_loop(&mut tui);
        drop(tui);
        drop(guard);
        outcome
    }

    fn restore_workspace(&mut self, target: Option<&std::path::Path>, restore: bool) {
        let saved = if restore {
            target.and_then(|target| session::load(&session_key(target)))
        } else {
            None
        };
        let active_path = self.buffer.path().map(PathBuf::from);
        let mut cursor = self.cursor;

        if let Some(saved) = &saved {
            let restore_active = target.is_none_or(std::path::Path::is_dir);
            if let Some(active) = &saved.active {
                if restore_active
                    && active.is_file()
                    && Some(active.as_path()) != active_path.as_deref()
                {
                    if let Ok(buffer) = Buffer::load(active) {
                        self.buffer = buffer;
                        self.history = History::new();
                        if let Some((line, col)) = saved.cursor_for(active) {
                            cursor = Cursor { line, col };
                        }
                    }
                }
            }
            let active_path = self.buffer.path().map(PathBuf::from);
            for path in &saved.open {
                if Some(path) == active_path.as_ref() || !path.is_file() {
                    continue;
                }
                if let Ok(buffer) = Buffer::load(path) {
                    let (line, col) = saved.cursor_for(path).unwrap_or((0, 0));
                    self.buffers.push(OpenDocument {
                        buffer,
                        cursor: Cursor { line, col },
                        scroll: 0,
                        anchor: None,
                        goal: None,
                        history: History::new(),
                        stamp: stamp(path),
                    });
                }
            }
        }

        self.cursor = cursor;
        let active_path = self.buffer.path().map(PathBuf::from);
        let workspace_path = active_path
            .clone()
            .or_else(|| self.image.as_ref().map(|image| image.path.clone()));
        let mut workspace = match &workspace_path {
            Some(path) => project_root_for(path)
                .and_then(|root| {
                    crate::project::load_manifest(&root)
                        .ok()
                        .map(|manifest| root.join(manifest.default))
                })
                .filter(|entry| entry.is_file())
                .map_or_else(
                    || Workspace::discover(path),
                    |entry| Workspace::from_root_file(&entry),
                ),
            None => Workspace::default(),
        };
        if let Some(saved) = &saved {
            if let Some(root) = &saved.root_file {
                if root.is_file() {
                    workspace.set_root(root);
                }
            }
            workspace.restore_expanded(saved.expanded.clone());
            if let Some((line, col)) = active_path
                .as_deref()
                .and_then(|path| saved.cursor_for(path))
            {
                self.cursor = Cursor { line, col };
            }
        }
        self.workspace = workspace;
        self.schedule_completion();
        self.active_stamp = active_path.as_deref().and_then(stamp);
        self.last_disk_check = Instant::now();
        self.rebuild_wrap();
        self.ensure_visible();
        self.rebuild_outline();
        self.refresh_project();
        self.request_git_status();
        self.request_gutter();
    }

    fn stash_active(&mut self) -> OpenDocument {
        OpenDocument {
            buffer: std::mem::take(&mut self.buffer),
            cursor: self.cursor,
            scroll: self.scroll,
            anchor: self.anchor,
            goal: self.goal,
            history: std::mem::take(&mut self.history),
            stamp: self.active_stamp.take(),
        }
    }

    fn apply_document(&mut self, document: OpenDocument) {
        self.buffer = document.buffer;
        self.cursor = document.cursor;
        self.scroll = document.scroll;
        self.anchor = document.anchor;
        self.goal = document.goal;
        self.history = document.history;
        self.active_stamp = document.stamp;
        self.rebuild_wrap();
        self.ensure_visible();
        self.prepare();
        self.dirty = true;
    }

    /// Decode an image and show it in the editor pane. The inspector keeps
    /// focus: there is no text to edit until a text file is opened again.
    fn open_image(&mut self, path: &Path) -> bool {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.set_message(format!("Cannot read {}: {error}", path.display()));
                return false;
            }
        };
        let (frames, width, height) = match decode_image(&bytes) {
            Ok(decoded) => decoded,
            Err(error) => {
                self.set_message(format!("Cannot decode {}: {error}", path.display()));
                return false;
            }
        };
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();

        if self.buffer.path().is_some() {
            let document = self.stash_active();
            self.buffers.push(document);
        }
        self.buffer = Buffer::new();
        self.history = History::new();
        self.cursor = Cursor::new();
        self.scroll = 0;
        self.anchor = None;
        self.goal = None;
        self.rebuild_wrap();
        let next_frame = if frames.len() > 1 {
            Some(Instant::now() + frames[0].delay)
        } else {
            None
        };
        self.image = Some(ImageView {
            path: path.to_path_buf(),
            name,
            width,
            height,
            frames,
            frame: 0,
            next_frame,
            uploaded_frame: None,
            placement: None,
        });
        self.focus = Focus::Inspector;
        self.set_message("Image view: open a text file to edit");
        self.dirty = true;
        true
    }

    fn open_document(&mut self, path: &std::path::Path, line: Option<usize>) {
        if is_image(path) {
            self.open_image(path);
            return;
        }
        if self.image.take().is_some() {
            self.image_reset = true;
            self.focus = Focus::Editor;
        }
        if self.buffer.path() == Some(path) {
            if let Some(line) = line {
                self.cursor.line = line.min(self.buffer.line_count().saturating_sub(1));
                self.cursor.col = 0;
                self.ensure_visible();
                self.dirty = true;
            }
            return;
        }

        let document = if let Some(index) = self
            .buffers
            .iter()
            .position(|document| document.buffer.path() == Some(path))
        {
            self.buffers.remove(index)
        } else {
            match Buffer::load(path) {
                Ok(buffer) => OpenDocument {
                    buffer,
                    cursor: Cursor::new(),
                    scroll: 0,
                    anchor: None,
                    goal: None,
                    history: History::new(),
                    stamp: stamp(path),
                },
                Err(error) => {
                    self.set_message(format!("Cannot open {}: {error}", path.display()));
                    return;
                }
            }
        };

        let previous = self.stash_active();
        self.buffers.push(previous);
        self.apply_document(document);
        if let Some(line) = line {
            self.cursor.line = line.min(self.buffer.line_count().saturating_sub(1));
            self.cursor.col = 0;
            self.ensure_visible();
        }
        self.workspace.expand_to(path);
        self.rebuild_outline();
        self.git_gutter.clear();
        self.request_gutter();
        self.save_session();
    }

    fn save_session(&mut self) {
        if !self.persist {
            return;
        }
        let Some(project) = self
            .project
            .as_ref()
            .map(|project| project.root.clone())
            .or_else(|| {
                (!self.workspace.root().as_os_str().is_empty())
                    .then(|| self.workspace.root().to_path_buf())
            })
            .or_else(|| {
                self.buffer
                    .path()
                    .and_then(std::path::Path::parent)
                    .map(Path::to_path_buf)
            })
        else {
            return;
        };
        let active = self.buffer.path().map(PathBuf::from);
        let mut cursors = Vec::new();
        if let Some(path) = &active {
            cursors.push(SavedCursor {
                path: path.clone(),
                line: self.cursor.line,
                col: self.cursor.col,
            });
        }
        for document in &self.buffers {
            if let Some(path) = document.buffer.path() {
                cursors.push(SavedCursor {
                    path: path.to_path_buf(),
                    line: document.cursor.line,
                    col: document.cursor.col,
                });
            }
        }
        let session = Session {
            project: Some(project.clone()),
            root_file: self.workspace.root_file().map(PathBuf::from),
            active,
            open: self
                .buffers
                .iter()
                .filter_map(|document| document.buffer.path().map(PathBuf::from))
                .collect(),
            cursors,
            expanded: self.workspace.expanded().cloned().collect(),
        };
        if let Err(error) = session::save(&project, &session) {
            self.set_message(format!("Session not saved: {error}"));
        }
    }

    fn rebuild_outline(&mut self) {
        let active = self.buffer.path().map(PathBuf::from);
        let mut items = Vec::new();
        for path in self.workspace.deps() {
            if Some(path) == active.as_ref() {
                items.extend(outline::scan(path, &self.buffer.text()));
            } else if let Ok(text) = std::fs::read_to_string(path) {
                items.extend(outline::scan(path, &text));
            }
        }
        if items.is_empty() {
            if let Some(path) = &active {
                items.extend(outline::scan(path, &self.buffer.text()));
            }
        }
        self.outline = items;
        let len = self.outline.len();
        if self.inspector.outline_selected >= len {
            self.inspector.outline_selected = len.saturating_sub(1);
        }
    }

    fn check_disk(&mut self) {
        let mut note = None;
        if let Some(path) = self.buffer.path().map(PathBuf::from) {
            let current = stamp(&path);
            if current != self.active_stamp {
                if self.buffer.modified() {
                    note = Some(format!(
                        "{} changed on disk; save or reload",
                        self.buffer.display_name()
                    ));
                } else if let Ok(buffer) = Buffer::load(&path) {
                    self.buffer = buffer;
                    self.history = History::new();
                    clamp_cursor(&self.buffer, &mut self.cursor);
                    self.rebuild_wrap();
                    self.ensure_visible();
                    self.schedule_build();
                    note = Some(format!("Reloaded {}", self.buffer.display_name()));
                }
                self.active_stamp = current;
            }
        }
        for document in &mut self.buffers {
            let Some(path) = document.buffer.path().map(PathBuf::from) else {
                continue;
            };
            let current = stamp(&path);
            if current != document.stamp {
                if document.buffer.modified() {
                    note = Some(format!(
                        "{} changed on disk; save or reload",
                        document.buffer.display_name()
                    ));
                } else if let Ok(buffer) = Buffer::load(&path) {
                    document.buffer = buffer;
                    document.history = History::new();
                    clamp_cursor(&document.buffer, &mut document.cursor);
                    note = Some(format!("Reloaded {}", document.buffer.display_name()));
                }
                document.stamp = current;
            }
        }
        if let Some(note) = note {
            self.set_message(note);
        }
    }

    fn git_ready(&self) -> bool {
        self.project
            .as_ref()
            .is_none_or(|project| project.git.is_ready())
    }

    fn git_root(&self) -> PathBuf {
        self.git_root
            .clone()
            .unwrap_or_else(|| self.workspace.root().to_path_buf())
    }

    fn request_git_status(&mut self) {
        if !self.git_ready() || self.workspace.root().as_os_str().is_empty() {
            self.git_status = None;
            self.git_gutter.clear();
            return;
        }
        let Some(tx) = &self.git_tx else {
            return;
        };
        let _ = tx.send(GitRequest::Status(self.workspace.root().to_path_buf()));
    }

    fn request_gutter(&mut self) {
        let Some(path) = self.buffer.path().map(PathBuf::from) else {
            self.git_gutter.clear();
            return;
        };
        if !self.git_ready() {
            self.git_gutter.clear();
            return;
        }
        let Some(tx) = &self.git_tx else {
            return;
        };
        let _ = tx.send(GitRequest::Gutter {
            root: self.git_root(),
            path,
        });
    }

    fn git_diff_selected(&mut self) {
        let Some(file) = self
            .git_status
            .as_ref()
            .and_then(|status| status.files.get(self.inspector.git_selected))
            .cloned()
        else {
            return;
        };
        let Some(tx) = &self.git_tx else {
            return;
        };
        let untracked = file.untracked();
        let _ = tx.send(GitRequest::Diff {
            root: self.git_root(),
            path: file.path,
            untracked,
        });
    }

    fn git_stage_selected(&mut self) {
        let Some(file) = self
            .git_status
            .as_ref()
            .and_then(|status| status.files.get(self.inspector.git_selected))
            .cloned()
        else {
            return;
        };
        if let Some(tx) = &self.git_tx {
            let _ = tx.send(GitRequest::Stage {
                root: self.git_root(),
                path: file.path,
            });
        }
    }

    fn git_unstage_selected(&mut self) {
        let Some(file) = self
            .git_status
            .as_ref()
            .and_then(|status| status.files.get(self.inspector.git_selected))
            .cloned()
        else {
            return;
        };
        if let Some(tx) = &self.git_tx {
            let _ = tx.send(GitRequest::Unstage {
                root: self.git_root(),
                path: file.path,
            });
        }
    }

    fn git_action(&mut self, key: KeyCode) -> bool {
        match key {
            KeyCode::Char('s') => {
                self.git_stage_selected();
                true
            }
            KeyCode::Char('S') => {
                if let Some(tx) = &self.git_tx {
                    let _ = tx.send(GitRequest::StageAll(self.git_root()));
                }
                true
            }
            KeyCode::Char('u') => {
                self.git_unstage_selected();
                true
            }
            KeyCode::Char('c') => {
                let (repo, files) = self.git_status.as_ref().map_or_else(
                    || (self.workspace.root().to_path_buf(), Vec::new()),
                    |status| (status.repo.clone(), status.files.clone()),
                );
                self.overlay = Some(Overlay::Commit(CommitState {
                    repo,
                    message: String::new(),
                    files,
                }));
                true
            }
            KeyCode::Char('l') => {
                if let Some(tx) = &self.git_tx {
                    let path = self
                        .git_status
                        .as_ref()
                        .and_then(|status| status.files.get(self.inspector.git_selected))
                        .map(|file| file.path.clone());
                    let _ = tx.send(GitRequest::Log {
                        root: self.git_root(),
                        path,
                    });
                }
                true
            }
            KeyCode::Char('b') => {
                if let (Some(path), Some(tx)) =
                    (self.buffer.path().map(PathBuf::from), &self.git_tx)
                {
                    let _ = tx.send(GitRequest::Blame {
                        root: self.git_root(),
                        path,
                    });
                }
                true
            }
            KeyCode::Char('r') => {
                self.set_message("Refreshing git...");
                self.request_git_status();
                self.request_gutter();
                true
            }
            _ => false,
        }
    }

    fn poll_git(&mut self) {
        let mut changed = false;
        while let Ok(reply) = self.git_rx.try_recv() {
            changed = true;
            match reply {
                GitReply::Status(Ok(status)) => {
                    self.git_root = Some(status.repo.clone());
                    let len = status.files.len();
                    self.git_status = Some(status);
                    if self.inspector.git_selected >= len {
                        self.inspector.git_selected = len.saturating_sub(1);
                    }
                }
                GitReply::Status(Err(error)) => {
                    self.git_status = None;
                    self.git_root = None;
                    if !error.is_empty() && error != "not a git repository" {
                        self.set_message(format!("Git: {error}"));
                    }
                }
                GitReply::Gutter(path, Ok(signs)) => {
                    if self.buffer.path() == Some(path.as_path()) {
                        self.git_gutter = signs;
                        self.dirty = true;
                    }
                }
                GitReply::Gutter(_, Err(_)) => self.git_gutter.clear(),
                GitReply::Text(title, Ok(lines)) => {
                    tracing::debug!(%title, lines = lines.len(), "git text");
                    let diff = title.starts_with("Diff");
                    self.overlay = Some(Overlay::Text(TextView {
                        title,
                        lines,
                        scroll: 0,
                        diff,
                    }));
                }
                GitReply::Text(title, Err(error)) => {
                    self.set_message(format!("{title}: {error}"));
                }
                GitReply::Done(Ok(message)) => {
                    let first = message.lines().next().unwrap_or("done").to_string();
                    self.set_message(format!("Git: {first}"));
                    self.request_git_status();
                    self.request_gutter();
                }
                GitReply::Done(Err(error)) => self.set_message(format!("Git: {error}")),
            }
        }
        if changed {
            self.dirty = true;
        }
    }

    fn event_loop(&mut self, tui: &mut term::Tui) -> Result<()> {
        while self.running {
            if term::signals::stop_requested() {
                self.snapshot_all();
                self.running = false;
                break;
            }
            self.poll_build();
            self.poll_setup();
            self.poll_logo();
            self.tick_project();
            self.tick_failure_safety();
            self.poll_completion();
            self.tick_completion();
            self.tick_build();
            self.tick_preview();
            self.tick_image();
            self.poll_preview();
            self.poll_git();
            if self.last_disk_check.elapsed() > Duration::from_millis(600) {
                self.last_disk_check = Instant::now();
                self.check_disk();
            }
            if self.dirty {
                tui.draw(|frame| ui::render(self, frame))?;
                self.dirty = false;
                self.present_preview(tui.backend_mut())?;
                self.present_image(tui.backend_mut())?;
                self.present_logo(tui.backend_mut())?;
                tui.backend_mut().flush()?;
            }

            let timeout = if self.raster_pending {
                RASTER_POLL_TIMEOUT
            } else {
                POLL_TIMEOUT
            };
            if event::poll(timeout)? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        self.handle_key(key);
                    }
                    Event::Resize(width, height) => self.resize(width, height),
                    Event::Mouse(mouse)
                        if mouse.kind == MouseEventKind::Down(MouseButton::Left) =>
                    {
                        let handled = self.handle_editor_click(mouse.column, mouse.row);
                        if !handled {
                            self.handle_preview_click(mouse.column, mouse.row);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.save_session();
        Ok(())
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        // A font-size change or a resize clears the terminal's images, and the
        // placements are stale. Upload again on the next frame.
        self.preview_placement = None;
        self.preview_uploaded = None;
        self.preview_active = 0;
        self.preview_reset = true;
        if let Some(image) = &mut self.image {
            image.uploaded_frame = None;
            image.placement = None;
        }
        self.logo_placed = false;
        self.logo_placement = None;
        self.rebuild_wrap();
        self.ensure_visible();
        self.prepare();
        self.dirty = true;
    }

    #[allow(clippy::too_many_lines)]
    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.setup.is_some() {
            self.handle_setup_key(key);
            self.prepare();
            self.dirty = true;
            return;
        }

        if self.image.is_some() && self.focus == Focus::Editor {
            self.focus = Focus::Inspector;
        }

        if self.overlay.is_some() {
            if self
                .keymap
                .lookup(key)
                .is_some_and(|spec| spec.id == commands::QUIT)
            {
                self.request_quit();
            } else {
                self.handle_overlay_key(key);
            }
            self.prepare();
            self.dirty = true;
            return;
        }

        if self.prompt.is_some() {
            if self
                .keymap
                .lookup(key)
                .is_some_and(|spec| spec.id == commands::QUIT)
            {
                self.request_quit();
            } else {
                self.handle_prompt_key(key);
            }
            self.prepare();
            self.dirty = true;
            return;
        }

        if key.code != KeyCode::Tab {
            self.tab_stops.clear();
        }

        if self.focus == Focus::Editor
            && (key.modifiers == KeyModifiers::NONE || key.modifiers == KeyModifiers::SHIFT)
        {
            if key.code == KeyCode::Tab {
                if self.completion.is_some() {
                    self.accept_completion();
                    self.prepare();
                    self.dirty = true;
                    return;
                }
                if !self.tab_stops.is_empty() {
                    self.next_tab_stop();
                    self.prepare();
                    self.dirty = true;
                    return;
                }
            }
            if self.completion.is_some() {
                match key.code {
                    KeyCode::Up if key.modifiers == KeyModifiers::NONE => {
                        self.move_completion(true);
                        return;
                    }
                    KeyCode::Down if key.modifiers == KeyModifiers::NONE => {
                        self.move_completion(false);
                        return;
                    }
                    KeyCode::Esc => {
                        let dismissed = self.completion.as_ref().map(|state| state.context.clone());
                        self.completion = None;
                        self.completion_dismissed = dismissed;
                        self.prepare();
                        self.dirty = true;
                        return;
                    }
                    KeyCode::Enter => {
                        self.completion = None;
                        self.tab_stops.clear();
                    }
                    _ => {}
                }
            }
        }

        if key.code == KeyCode::Esc && self.focus == Focus::Editor && self.image.is_none() {
            if self.anchor.is_some() {
                self.clear_selection();
            } else {
                self.open_settings();
            }
            self.prepare();
            self.dirty = true;
            return;
        }

        if self.handle_inspector_key(key) {
            self.dirty = true;
            return;
        }

        if let Some(spec) = self.keymap.lookup(key) {
            tracing::debug!(command = spec.id, "dispatch");
            if self.focus == Focus::Editor || is_global(spec.id) {
                self.dispatch(spec.id);
            }
            self.prepare();
            self.dirty = true;
            return;
        }

        if self.focus == Focus::Editor
            && (key.modifiers == KeyModifiers::NONE || key.modifiers == KeyModifiers::SHIFT)
        {
            if let KeyCode::Char(ch) = key.code {
                self.type_character(ch);
                self.prepare();
                self.dirty = true;
            }
        }
    }

    /// Refresh the syntax cache for the current buffer.
    pub fn prepare(&mut self) {
        let theme_name = self.config.theme.name.clone();
        let is_tex = self
            .buffer
            .path()
            .and_then(|path| path.extension())
            .and_then(|ext| ext.to_str())
            .is_none_or(|ext| ext == "tex");
        self.syntax
            .prepare(&self.buffer, &self.theme, &theme_name, is_tex);
    }

    /// Recompute the popup for the cursor's context. Cheap enough for every
    /// keystroke: the index is built elsewhere.
    fn refresh_completion(&mut self) {
        if !self.completion_allowed() {
            self.completion = None;
            return;
        }
        let line = self.buffer.line_str(self.cursor.line);
        let Some(context) = complete::detect(&line, self.cursor.col) else {
            self.completion = None;
            return;
        };
        if self.completion_dismissed.as_ref() == Some(&context) {
            self.completion = None;
            return;
        }
        let math = matches!(context, complete::Context::Command { .. })
            && complete::math_at(&self.buffer.text(), self.cursor.char_index(&self.buffer));
        let items = complete::items_in(&self.completion_index, &context, math);
        if items.is_empty() {
            self.completion = None;
            return;
        }
        self.completion = Some(CompletionState {
            context,
            items,
            selected: 0,
        });
    }

    fn completion_allowed(&self) -> bool {
        self.config.editor.suggestions
            && self.focus == Focus::Editor
            && self.overlay.is_none()
            && self.prompt.is_none()
            && self.setup.is_none()
            && self.image.is_none()
    }

    /// The dim suffix shown after the cursor.
    pub fn ghost_text(&self) -> Option<String> {
        if !self.config.editor.ghost_text {
            return None;
        }
        let state = self.completion.as_ref()?;
        let item = state.items.get(state.selected)?;
        let typed = match &state.context {
            complete::Context::Command { prefix, .. } => format!("\\{prefix}"),
            other => other.prefix().to_string(),
        };
        item.ghost(&typed)
    }

    /// Ask for a fresh index, off the UI thread.
    fn request_completion_index(&mut self) {
        if self.completion_rx.is_some() {
            self.completion_due = Some(Instant::now() + Duration::from_millis(400));
            return;
        }
        let root = self
            .project
            .as_ref()
            .map(|project| project.root.clone())
            .or_else(|| {
                (!self.workspace.root().as_os_str().is_empty())
                    .then(|| self.workspace.root().to_path_buf())
            })
            .or_else(|| {
                self.buffer
                    .path()
                    .and_then(std::path::Path::parent)
                    .map(Path::to_path_buf)
            });
        let active = self
            .buffer
            .path()
            .map(|path| (path.to_path_buf(), self.buffer.text()));
        let (tx, rx) = mpsc::channel();
        self.completion_rx = Some(rx);
        std::thread::spawn(move || {
            let active = active
                .as_ref()
                .map(|(path, text)| (path.as_path(), text.as_str()));
            let index = CompletionIndex::build(root.as_deref(), active);
            let _ = tx.send(index);
        });
    }

    fn tick_completion(&mut self) {
        if self.completion_due.is_some_and(|due| Instant::now() >= due) {
            self.completion_due = None;
            self.request_completion_index();
        }
    }

    fn schedule_completion(&mut self) {
        self.completion_due = Some(Instant::now() + Duration::from_millis(700));
    }

    fn poll_completion(&mut self) {
        let Some(rx) = &self.completion_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(index) => {
                self.completion_rx = None;
                self.completion_index = Arc::new(index);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.completion_rx = None,
        }
    }

    /// Accept the selected completion, replacing the context on the line.
    fn accept_completion(&mut self) {
        let Some(state) = self.completion.take() else {
            return;
        };
        let Some(item) = state.items.get(state.selected).cloned() else {
            return;
        };
        let (start, end) = state.context.range();
        let before = self.cursor;
        let start_char = self.buffer.char_index(self.cursor.line, start);
        let end_char = self.buffer.char_index(self.cursor.line, end);
        let removed = self.buffer.text_range(start_char, end_char);
        self.buffer.remove(start_char, end_char);
        self.buffer.insert(start_char, &item.insert);
        let inserted_chars = item.insert.chars().count();
        let after = self.cursor_at_char(start_char + inserted_chars);
        let stops: Vec<usize> = item
            .tab_stops
            .iter()
            .map(|offset| start_char + offset)
            .collect();
        self.cursor = match stops.first() {
            Some(stop) => self.cursor_at_char(*stop),
            None => after,
        };
        self.tab_stops = stops.into_iter().skip(1).collect();
        self.anchor = None;
        self.goal = None;
        self.record(
            start_char,
            removed,
            item.insert,
            before,
            self.cursor,
            Group::Insert,
        );
        self.ensure_visible();
        self.schedule_build();
        self.completion_dismissed = None;
        self.refresh_completion();
        self.dirty = true;
    }

    fn next_tab_stop(&mut self) {
        if self.tab_stops.is_empty() {
            return;
        }
        let stop = self.tab_stops.remove(0);
        self.cursor = self.cursor_at_char(stop);
        self.goal = None;
        self.ensure_visible();
        self.dirty = true;
    }

    fn move_completion(&mut self, up: bool) {
        let Some(state) = &mut self.completion else {
            return;
        };
        let len = state.items.len();
        if len == 0 {
            return;
        }
        state.selected = if up {
            state.selected.saturating_sub(1)
        } else {
            (state.selected + 1).min(len - 1)
        };
        self.dirty = true;
    }

    fn dispatch(&mut self, id: &str) {
        self.completion = None;
        match id {
            commands::QUIT => self.request_quit(),
            commands::REDRAW => self.dirty = true,
            commands::NEW => self.new_buffer(),
            commands::CLOSE => self.close_buffer(),
            commands::BUFFER_NEXT => self.cycle_buffer(true),
            commands::BUFFER_PREVIOUS => self.cycle_buffer(false),
            commands::BUFFER_LIST => self.open_buffer_list(),
            commands::SAVE => self.save(),
            commands::SAVE_AS => self.open_file_dialog(FileMode::SaveAs),
            commands::OPEN => self.open_file_dialog(FileMode::Open),
            commands::FILE_RELOAD => self.reload_active(),
            commands::UNDO => self.undo(),
            commands::REDO => self.redo(),
            commands::SELECT_ALL => self.select_all(),
            commands::COPY => self.copy(),
            commands::CUT => self.cut(),
            commands::PASTE => self.paste(),
            commands::FIND => self.open_find_prompt(),
            commands::FIND_NEXT => self.find_again(true),
            commands::FIND_PREVIOUS => self.find_again(false),
            commands::PALETTE => self.open_palette(),
            commands::HELP => self.open_help(),
            commands::LICENSE => {
                self.overlay = Some(Overlay::License(LicenseState::default()));
            }
            commands::RESET_KEYS => self.overlay = Some(Overlay::ResetKeys),
            commands::BUILD => self.build(true),
            commands::TOGGLE_INSPECTOR => self.toggle_inspector(),
            commands::FOCUS_EDITOR => self.focus_editor(),
            commands::FOCUS_INSPECTOR => self.focus_inspector(),
            commands::INSPECTOR_PROBLEMS => self.show_inspector(InspectorTab::Problems),
            commands::INSPECTOR_LOG => self.show_inspector(InspectorTab::Log),
            commands::INSPECTOR_PREVIEW => self.show_inspector(InspectorTab::Preview),
            commands::INSPECTOR_FILES => self.show_inspector(InspectorTab::Files),
            commands::INSPECTOR_OUTLINE => self.show_inspector(InspectorTab::Outline),
            commands::INSPECTOR_GIT => self.show_inspector(InspectorTab::Git),
            commands::REPLACE => self.open_replace_prompt(),
            commands::NEWLINE => self.smart_newline(),
            commands::TAB => {
                let spaces = " ".repeat(self.config.editor.tab_width);
                self.insert_text(&spaces, Group::Insert);
            }
            commands::BACKSPACE => self.backspace(),
            commands::DELETE => self.delete(),
            commands::MOVE_LEFT => self.move_left(false),
            commands::MOVE_RIGHT => self.move_right(false),
            commands::MOVE_UP => self.move_rows(1, true, false),
            commands::MOVE_DOWN => self.move_rows(1, false, false),
            commands::MOVE_PAGE_UP => {
                let rows = self.page_rows();
                self.move_rows(rows, true, false);
            }
            commands::MOVE_PAGE_DOWN => {
                let rows = self.page_rows();
                self.move_rows(rows, false, false);
            }
            commands::MOVE_HOME => self.move_home(false),
            commands::MOVE_END => self.move_end(false),
            commands::MOVE_DOC_START => self.move_to_start(false),
            commands::MOVE_DOC_END => self.move_to_end(false),
            commands::SELECT_LEFT => self.move_left(true),
            commands::SELECT_RIGHT => self.move_right(true),
            commands::SELECT_UP => self.move_rows(1, true, true),
            commands::SELECT_DOWN => self.move_rows(1, false, true),
            commands::SELECT_PAGE_UP => {
                let rows = self.page_rows();
                self.move_rows(rows, true, true);
            }
            commands::SELECT_PAGE_DOWN => {
                let rows = self.page_rows();
                self.move_rows(rows, false, true);
            }
            commands::SELECT_HOME => self.move_home(true),
            commands::SELECT_END => self.move_end(true),
            commands::SELECT_DOC_START => self.move_to_start(true),
            commands::SELECT_DOC_END => self.move_to_end(true),
            _ => {}
        }
    }

    fn toggle_inspector(&mut self) {
        if self.inspector.open {
            self.inspector.open = false;
            if self.focus == Focus::Inspector {
                self.focus = Focus::Editor;
            }
        } else {
            if self.width < 74 {
                self.set_message("Terminal too narrow for the inspector");
                return;
            }
            self.inspector.open = true;
        }
        self.rebuild_wrap();
        self.ensure_visible();
    }

    fn show_inspector(&mut self, tab: InspectorTab) {
        if self.width < 74 {
            self.set_message("Terminal too narrow for the inspector");
            return;
        }
        self.inspector.open = true;
        self.inspector.tab = tab;
        self.focus = Focus::Inspector;
        match tab {
            InspectorTab::Preview => self.request_preview(),
            InspectorTab::Files => self.workspace.refresh(),
            InspectorTab::Outline => self.rebuild_outline(),
            InspectorTab::Git => {
                self.inspector.git_selected = 0;
                self.request_git_status();
            }
            InspectorTab::Problems => self.refresh_project(),
            InspectorTab::Log => {}
        }
        self.rebuild_wrap();
        self.ensure_visible();
    }

    fn focus_editor(&mut self) {
        if self.image.is_some() {
            self.set_message("Open a text file to edit");
            return;
        }
        self.focus = Focus::Editor;
    }

    fn focus_inspector(&mut self) {
        if !self.inspector.open {
            if self.width < 74 {
                self.set_message("Terminal too narrow for the inspector");
                return;
            }
            self.inspector.open = true;
            self.rebuild_wrap();
            self.ensure_visible();
        }
        self.focus = Focus::Inspector;
    }

    fn inspector_step(&mut self, up: bool) {
        match self.inspector.tab {
            InspectorTab::Problems => {
                let len = self.problems.len();
                if len == 0 {
                    return;
                }
                self.inspector.selected = if up {
                    self.inspector.selected.saturating_sub(1)
                } else {
                    (self.inspector.selected + 1).min(len - 1)
                };
            }
            InspectorTab::Files => self.workspace.select(up),
            InspectorTab::Outline => {
                let len = self.outline.len();
                if len == 0 {
                    return;
                }
                if up {
                    self.inspector.outline_selected =
                        self.inspector.outline_selected.saturating_sub(1);
                } else {
                    self.inspector.outline_selected =
                        (self.inspector.outline_selected + 1).min(len - 1);
                }
            }
            InspectorTab::Preview => {}
            InspectorTab::Git => {
                let len = self
                    .git_status
                    .as_ref()
                    .map_or(0, |status| status.files.len());
                if len == 0 {
                    return;
                }
                self.inspector.git_selected = if up {
                    self.inspector.git_selected.saturating_sub(1)
                } else {
                    (self.inspector.git_selected + 1).min(len - 1)
                };
            }
            InspectorTab::Log => {
                self.inspector.log_scroll = if up {
                    self.inspector.log_scroll.saturating_add(3)
                } else {
                    self.inspector.log_scroll.saturating_sub(3)
                };
            }
        }
    }

    fn inspector_page(&mut self, up: bool) {
        for _ in 0..5 {
            self.inspector_step(up);
        }
    }

    fn inspector_enter(&mut self) {
        match self.inspector.tab {
            InspectorTab::Problems => {
                let Some(problem) = self.problems.get(self.inspector.selected).cloned() else {
                    return;
                };
                if let Some(path) = problem.path.clone() {
                    self.open_document(&path, Some(problem.line));
                    self.focus = Focus::Editor;
                    self.ensure_visible();
                    return;
                }
                let line = problem.line.min(self.buffer.line_count().saturating_sub(1));
                self.cursor = Cursor { line, col: 0 };
                self.focus = Focus::Editor;
                self.goal = None;
                self.ensure_visible();
            }
            InspectorTab::Files => {
                let Some(entry) = self.workspace.selected_entry().cloned() else {
                    return;
                };
                if entry.is_dir {
                    self.workspace.toggle(&entry.path);
                } else {
                    self.open_document(&entry.path, None);
                }
            }
            InspectorTab::Outline => {
                let Some(item) = self.outline.get(self.inspector.outline_selected).cloned() else {
                    return;
                };
                self.open_document(&item.file, Some(item.line));
                self.focus = Focus::Editor;
                self.ensure_visible();
            }
            InspectorTab::Git => self.git_diff_selected(),
            InspectorTab::Log | InspectorTab::Preview => {}
        }
    }

    #[allow(clippy::too_many_lines)]
    fn file_action(&mut self, key: KeyCode) -> bool {
        let Some(entry) = self.workspace.selected_entry().cloned() else {
            return false;
        };
        match key {
            KeyCode::Char('r') => {
                let is_document = std::fs::read_to_string(&entry.path).is_ok_and(|text| {
                    text.lines()
                        .any(|line| line.trim_start().starts_with("\\documentclass"))
                });
                if entry.is_dir || entry.path.extension().is_none_or(|ext| ext != "tex") {
                    self.set_message("Select a .tex file");
                } else if !is_document {
                    self.set_message("That file has no \\documentclass");
                } else if entry.is_root_file {
                    self.set_message("Already the root");
                } else {
                    self.workspace.set_root(&entry.path);
                    self.git_root = None;
                    self.rebuild_outline();
                    self.request_git_status();
                    self.request_gutter();
                    self.save_session();
                    self.set_message(format!(
                        "Root: {}",
                        self.workspace
                            .root_file()
                            .and_then(|path| path.file_name())
                            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
                    ));
                }
                true
            }
            KeyCode::Char('f') => {
                self.open_prompt(PromptAction::FileFilter, "Filter: ");
                true
            }
            KeyCode::Char('n') => {
                let directory = if entry.is_dir {
                    entry.path.clone()
                } else {
                    entry
                        .path
                        .parent()
                        .map_or_else(|| entry.path.clone(), Path::to_path_buf)
                };
                self.open_file_dialog_at(
                    FileMode::NewFile,
                    directory,
                    "untitled.tex".to_string(),
                    None,
                );
                true
            }
            KeyCode::Char('N') => {
                let directory = if entry.is_dir {
                    entry.path.clone()
                } else {
                    entry
                        .path
                        .parent()
                        .map_or_else(|| entry.path.clone(), Path::to_path_buf)
                };
                self.open_file_dialog_at(
                    FileMode::NewFolder,
                    directory,
                    "untitled".to_string(),
                    None,
                );
                true
            }
            KeyCode::F(2) => {
                self.overlay = Some(Overlay::FileDialog(FileDialogState::for_rename(
                    &entry.path,
                )));
                self.dirty = true;
                true
            }
            KeyCode::Delete => {
                self.overlay = Some(Overlay::Confirm(ConfirmState {
                    subject: format!("Delete {}?", entry.path.display()),
                    detail: "This cannot be undone.".to_string(),
                    action: ConfirmAction::Delete(entry.path.clone()),
                    return_to: None,
                }));
                self.dirty = true;
                true
            }
            KeyCode::Char('d') => {
                if entry.is_dir {
                    self.set_message("Duplicate works on files");
                } else {
                    self.duplicate_path(&entry.path);
                }
                true
            }
            KeyCode::Right => {
                if entry.is_dir {
                    if !self.workspace_contains_expanded(&entry.path) {
                        self.workspace.toggle(&entry.path);
                    }
                    if let Some(index) = self
                        .workspace
                        .entries()
                        .iter()
                        .position(|candidate| candidate.path == entry.path)
                    {
                        if self
                            .workspace
                            .entries()
                            .get(index + 1)
                            .is_some_and(|next| next.depth > entry.depth)
                        {
                            self.workspace.selected = index + 1;
                        }
                    }
                }
                true
            }
            KeyCode::Left => {
                if entry.is_dir && self.workspace_contains_expanded(&entry.path) {
                    self.workspace.toggle(&entry.path);
                    return true;
                }
                if let Some(parent) = entry.path.parent() {
                    if parent.starts_with(self.workspace.root()) && parent != entry.path {
                        if let Some(index) = self
                            .workspace
                            .entries()
                            .iter()
                            .position(|candidate| candidate.path == parent)
                        {
                            self.workspace.selected = index;
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn workspace_contains_expanded(&self, path: &std::path::Path) -> bool {
        self.workspace
            .expanded()
            .any(|directory| directory.as_path() == path)
    }

    #[allow(clippy::too_many_lines)]
    fn build(&mut self, manual: bool) {
        if matches!(self.build, BuildState::Building { .. }) {
            if manual {
                self.set_message("A build is already running");
            }
            return;
        }
        let active = self.buffer.path().map(std::path::Path::to_path_buf);
        let root = if let Some(project) = &self.project {
            let entry = active
                .as_ref()
                .filter(|path| project.has_entrypoint(path))
                .cloned()
                .unwrap_or_else(|| project.default_entrypoint());
            Some(entry)
        } else {
            self.workspace
                .root_file()
                .map(std::path::Path::to_path_buf)
                .or_else(|| active.clone())
        };
        let Some(path) = root else {
            if manual {
                self.set_message("Save the document before building");
            }
            return;
        };

        let text = if active.as_deref() == Some(path.as_path()) {
            self.buffer.text()
        } else if let Some(document) = self
            .buffers
            .iter()
            .find(|document| document.buffer.path() == Some(path.as_path()))
        {
            document.buffer.text()
        } else {
            match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) => {
                    self.set_message(format!("Cannot read {}: {error}", path.display()));
                    return;
                }
            }
        };

        // PhiTeX's buffer override path does not preserve non-ASCII text
        // reliably. Save modified included files first and let the engine
        // read them from disk; clean buffers need no override at all.
        for document in &mut self.buffers {
            let Some(file) = document.buffer.path().map(PathBuf::from) else {
                continue;
            };
            if file == path || !document.buffer.modified() {
                continue;
            }
            if let Err(error) = document.buffer.save(&file) {
                self.set_message(format!("Cannot save {}: {error}", file.display()));
                return;
            }
            document.buffer.set_modified(false);
            document.history.mark_saved();
            document.stamp = stamp(&file);
        }
        if let Some(file) = &active {
            if file != &path && self.buffer.modified() {
                if let Err(error) = self.buffer.save(file) {
                    self.set_message(format!("Cannot save {}: {error}", file.display()));
                    return;
                }
                self.buffer.set_modified(false);
                self.history.mark_saved();
                self.active_stamp = stamp(file);
            }
        }
        let files: Vec<(PathBuf, String)> = Vec::new();

        let Some(tx) = &self.build_tx else {
            self.set_message("The build worker is not running");
            return;
        };
        let shell_escape = self
            .project
            .as_ref()
            .is_some_and(|project| project.manifest.shell_escape);
        let engine = self
            .project
            .as_ref()
            .map_or(crate::tex::TexEngine::PdfLatex, |project| {
                project.manifest.engine
            });
        let request = BuildRequest {
            path,
            text,
            files,
            shell_escape,
            engine,
        };
        if tx.send(request).is_err() {
            self.build_tx = None;
            self.set_message("The build worker stopped");
            return;
        }
        self.build = BuildState::Building {
            started: Instant::now(),
        };
        self.build_manual = manual;
        if manual {
            self.set_message("Building...");
        }
    }

    fn schedule_build(&mut self) {
        if !self.config.build.auto {
            return;
        }
        if self.buffer.path().is_none() && self.workspace.root_file().is_none() {
            return;
        }
        self.build_due = Some(Instant::now() + Duration::from_millis(self.config.build.delay_ms));
    }

    fn tick_build(&mut self) {
        if self.build_due.is_some_and(|due| Instant::now() >= due)
            && !matches!(self.build, BuildState::Building { .. })
        {
            self.build_due = None;
            self.build(false);
        }
    }

    fn poll_build(&mut self) {
        match self.build_rx.try_recv() {
            Ok(report) => {
                self.apply_report(report);
                self.dirty = true;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                if self.build_tx.is_some() {
                    self.build_tx = None;
                    if matches!(self.build, BuildState::Building { .. }) {
                        self.build_problems = vec![Problem {
                            line: 0,
                            severity: Severity::Error,
                            message: "the build worker stopped".to_string(),
                            path: None,
                        }];
                        self.sync_problems();
                        self.build = BuildState::Failed {
                            elapsed: Duration::ZERO,
                            errors: 1,
                        };
                        self.set_message("Build failed");
                        self.open_problems();
                    }
                    self.dirty = true;
                }
            }
        }
    }

    fn apply_report(&mut self, report: BuildReport) {
        let elapsed = report.elapsed;
        let refresh_preview = report.success;
        let synctex = report
            .synctex
            .as_deref()
            .and_then(|path| crate::tex::synctex::SyncTex::open(path).ok());
        if let Some(path) = report.pdf.as_deref() {
            if let Ok(bytes) = std::fs::read(path) {
                self.preview.hash = fnv(&bytes);
                self.preview.pdf = Some(Arc::new(bytes));
            }
        }
        self.build_log = report.log;
        self.build_problems = report.problems;
        self.sync_problems();

        if report.success {
            if let Some(pdf) = report.pdf.as_deref() {
                self.copy_build_output(pdf);
            }
            tracing::debug!(
                present = synctex.is_some(),
                empty = synctex
                    .as_ref()
                    .is_some_and(crate::tex::synctex::SyncTex::is_empty),
                "synctex"
            );
            self.synctex = synctex;
            self.build = BuildState::Ok {
                elapsed,
                pdf: report.pdf,
            };
            if self.build_manual {
                self.set_message(format!("Built in {} ms", elapsed.as_millis()));
            }
            if refresh_preview {
                self.request_view();
            }
        } else {
            let errors = self
                .problems
                .iter()
                .filter(|p| p.severity == Severity::Error)
                .count();
            let errors = errors.max(1);
            self.build = BuildState::Failed { elapsed, errors };
            if self.build_manual {
                self.set_message(format!(
                    "Build failed with {errors} error{}",
                    if errors == 1 { "" } else { "s" }
                ));
                self.open_problems();
            }
        }
        self.build_manual = false;
    }

    /// Mirror a successful build into the project's `build/`, so the project
    /// is self-contained. The preview keeps using the cache copy.
    fn copy_build_output(&self, pdf: &std::path::Path) {
        let Some(project) = &self.project else {
            return;
        };
        let Some(name) = pdf.file_name() else {
            return;
        };
        let directory = project.root.join("build");
        if std::fs::create_dir_all(&directory).is_ok() {
            let _ = std::fs::copy(pdf, directory.join(name));
        }
    }

    fn open_problems(&mut self) {
        if self.width >= 74 && !self.inspector.open {
            self.inspector.open = true;
            self.rebuild_wrap();
            self.ensure_visible();
        }
        self.inspector.tab = InspectorTab::Problems;
        self.inspector.selected = 0;
        self.refresh_project();
    }

    /// Merge build diagnostics and project issues into the Problems tab.
    fn sync_problems(&mut self) {
        let mut problems =
            Vec::with_capacity(self.build_problems.len() + self.project_problems.len());
        problems.extend(self.build_problems.iter().cloned());
        problems.extend(self.project_problems.iter().cloned());
        self.problems = problems;
        if self.inspector.selected >= self.problems.len() {
            self.inspector.selected = self.problems.len().saturating_sub(1);
        }
    }

    /// Re-read the manifest and rerun the project check. Called on open, save,
    /// setup and when the Problems tab is shown, never per keystroke.
    fn refresh_project(&mut self) {
        let target = self
            .buffer
            .path()
            .map(PathBuf::from)
            .or_else(|| self.workspace.root_file().map(PathBuf::from));
        let Some(target) = target else {
            self.legacy_project_state(None);
            return;
        };
        let Some(root) = project_root_for(&target) else {
            self.legacy_project_state(Some(&target));
            return;
        };
        let report = crate::project::check(&root);
        self.project = crate::project::Project::find(&root).ok();
        self.project_problems = report.issues.iter().map(issue_to_problem).collect();
        self.sync_problems();
        self.maybe_offer_setup();
    }

    fn legacy_project_state(&mut self, target: Option<&std::path::Path>) {
        self.project = None;
        self.project_problems.clear();
        if let Some(path) = target {
            self.project_problems.push(Problem {
                line: 0,
                severity: Severity::Warning,
                message: "no mutproject.toml here; project checks are off, run `mut init`"
                    .to_string(),
                path: Some(path.to_path_buf()),
            });
        }
        self.sync_problems();
    }

    /// Show the setup card once per session, and only when Git is not ready.
    fn maybe_offer_setup(&mut self) {
        if self.setup_shown {
            return;
        }
        let Some(project) = &self.project else {
            return;
        };
        if project.git.is_ready() {
            return;
        }
        self.setup_shown = true;
        self.setup = Some(SetupCard {
            step: SetupStep::Offer,
            name: String::new(),
            email: String::new(),
            git: project.git.clone(),
            root: project.root.clone(),
        });
    }

    fn dismiss_setup(&mut self) {
        self.setup = None;
        self.setup_rx = None;
        self.set_message("Continuing without Git; `mut check` will fail until a repository exists");
    }

    fn start_setup(&mut self, name: Option<String>, email: Option<String>) {
        let Some(card) = self.setup.as_mut() else {
            return;
        };
        let root = card.root.clone();
        card.step = SetupStep::Busy;
        let (tx, rx) = mpsc::channel();
        self.setup_rx = Some(rx);
        std::thread::spawn(move || {
            let result =
                crate::project::scaffold::init(&root, false, name.as_deref(), email.as_deref())
                    .map(|_| ());
            let _ = tx.send(result);
        });
    }

    fn tick_preview(&mut self) {
        if self.preview_due.is_some_and(|due| Instant::now() >= due) {
            self.preview_due = None;
            self.request_view();
        }
    }

    fn tick_image(&mut self) {
        let Some(image) = self.image.as_mut() else {
            return;
        };
        if image.frames.len() < 2 {
            return;
        }
        let Some(due) = image.next_frame else {
            return;
        };
        if Instant::now() < due {
            return;
        }
        image.frame = (image.frame + 1) % image.frames.len();
        image.next_frame = Some(Instant::now() + image.frames[image.frame].delay);
        image.uploaded_frame = None;
        image.placement = None;
        self.dirty = true;
    }

    fn tick_project(&mut self) {
        if self.project_due.is_some_and(|due| Instant::now() >= due) {
            self.project_due = None;
            self.refresh_project();
        }
    }

    fn poll_setup(&mut self) {
        let Some(rx) = &self.setup_rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.setup_rx = None;
                if let Some(card) = &mut self.setup {
                    card.step = SetupStep::Error("the setup worker stopped".to_string());
                }
                self.dirty = true;
                return;
            }
        };
        self.setup_rx = None;
        match result {
            Ok(()) => {
                self.setup = None;
                self.refresh_project();
                self.request_git_status();
                self.request_gutter();
                self.set_message("Repository created");
            }
            Err(error) => {
                if let Some(card) = &mut self.setup {
                    card.step = SetupStep::Error(error);
                }
            }
        }
        self.dirty = true;
    }

    fn handle_setup_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('q' | 'c'))
        {
            self.running = false;
            return;
        }
        let mut start: Option<(Option<String>, Option<String>)> = None;
        let mut dismiss = false;
        if let Some(card) = self.setup.as_mut() {
            match card.step.clone() {
                SetupStep::Offer => match key.code {
                    KeyCode::Char('c') | KeyCode::Enter => {
                        if matches!(card.git, crate::git::GitState::Missing) {
                            dismiss = true;
                        } else if crate::git::identity(&card.root).is_some() {
                            start = Some((None, None));
                        } else {
                            card.step = SetupStep::Name;
                        }
                    }
                    KeyCode::Esc | KeyCode::Char('q' | 'x') => dismiss = true,
                    _ => {}
                },
                SetupStep::Name => match key.code {
                    KeyCode::Enter => card.step = SetupStep::Email,
                    KeyCode::Esc => dismiss = true,
                    KeyCode::Backspace => {
                        card.name.pop();
                    }
                    KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        card.name.push(character);
                    }
                    _ => {}
                },
                SetupStep::Email => match key.code {
                    KeyCode::Enter => {
                        let name = card.name.trim().to_string();
                        let email = card.email.trim().to_string();
                        if name.is_empty() || email.is_empty() {
                            card.step = SetupStep::Error(
                                "Git identity needs both a name and an email".to_string(),
                            );
                        } else {
                            start = Some((Some(name), Some(email)));
                        }
                    }
                    KeyCode::Esc => dismiss = true,
                    KeyCode::Backspace => {
                        card.email.pop();
                    }
                    KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        card.email.push(character);
                    }
                    _ => {}
                },
                SetupStep::Busy => {}
                SetupStep::Error(_) => {
                    if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                        dismiss = true;
                    }
                }
            }
        }
        if dismiss {
            self.dismiss_setup();
        }
        if let Some((name, email)) = start {
            self.start_setup(name, email);
        }
    }

    /// Handle a key while the inspector has focus. True when the key was
    /// used, so global keys still reach the keymap.
    fn handle_inspector_key(&mut self, key: KeyEvent) -> bool {
        if self.focus != Focus::Inspector {
            return false;
        }
        if key.code == KeyCode::Esc {
            if self.image.is_some() {
                return true;
            }
            self.focus = Focus::Editor;
            return true;
        }
        if key.modifiers == KeyModifiers::SHIFT
            && matches!(key.code, KeyCode::Left | KeyCode::Right)
        {
            self.resize_inspector(key.code == KeyCode::Left);
            return true;
        }
        // Modified chords belong to the global keymap, even when the inspector
        // has focus. Otherwise Ctrl+P would be read as a page turn.
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return false;
        }
        if self.inspector.tab == InspectorTab::Files && self.file_action(key.code) {
            return true;
        }
        if self.inspector.tab == InspectorTab::Git && self.git_action(key.code) {
            return true;
        }
        if self.inspector.tab == InspectorTab::Preview {
            match key.code {
                KeyCode::Char('+' | '=') => self.preview_zoom(1.25),
                KeyCode::Char('-') => self.preview_zoom(0.8),
                KeyCode::Char('0') => self.preview_reset(),
                KeyCode::PageDown => self.preview_page(true),
                KeyCode::PageUp => self.preview_page(false),
                KeyCode::Char('i') => self.preview_invert(),
                KeyCode::Left if key.modifiers == KeyModifiers::NONE => {
                    self.preview_pan(-0.08, 0.0);
                }
                KeyCode::Right if key.modifiers == KeyModifiers::NONE => {
                    self.preview_pan(0.08, 0.0);
                }
                KeyCode::Down if key.modifiers == KeyModifiers::NONE => {
                    self.preview_pan(0.0, 0.08);
                }
                KeyCode::Up if key.modifiers == KeyModifiers::NONE => {
                    self.preview_pan(0.0, -0.08);
                }
                _ => return false,
            }
            return true;
        }
        match key.code {
            KeyCode::Up => self.inspector_step(true),
            KeyCode::Down => self.inspector_step(false),
            KeyCode::PageUp => self.inspector_page(true),
            KeyCode::PageDown => self.inspector_page(false),
            KeyCode::Enter => self.inspector_enter(),
            _ => return false,
        }
        true
    }

    /// A click in the preview asks SyncTeX for the source line under the
    /// pointer. The click is in cells; the placement knows its crop and
    /// scale, so the point maps back through the same geometry as the image.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    /// A left click in the editor body places the cursor. The cell is mapped
    /// back through the wrapped and bidi-ordered row.
    fn handle_editor_click(&mut self, column: u16, row: u16) -> bool {
        self.completion = None;
        if self.image.is_some()
            || self.overlay.is_some()
            || self.setup.is_some()
            || self.prompt.is_some()
        {
            return false;
        }
        let area = crate::ui::editor_rect(self);
        if column < area.x
            || column >= area.x.saturating_add(area.width)
            || row < area.y
            || row >= area.y.saturating_add(area.height)
        {
            return false;
        }
        let target_row = self
            .scroll
            .saturating_add(usize::from(row.saturating_sub(area.y)));
        let gutter = self.gutter_width();
        let visual = usize::from(column.saturating_sub(area.x).saturating_sub(gutter));
        let (line, col) = self.wrap.pos_at(&self.buffer, target_row, visual);
        self.cursor = Cursor { line, col };
        self.anchor = None;
        self.goal = None;
        self.focus = Focus::Editor;
        self.ensure_visible();
        self.prepare();
        self.dirty = true;
        true
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn handle_preview_click(&mut self, column: u16, row: u16) {
        if !self.preview_visible() {
            return;
        }
        let (Some(image), Some(placement)) = (self.preview.image.clone(), self.preview_placement)
        else {
            return;
        };
        let (at_x, at_y) = placement.at;
        let (columns, rows) = placement.cells;
        if column < at_x
            || row < at_y
            || column >= at_x.saturating_add(columns)
            || row >= at_y.saturating_add(rows)
        {
            return;
        }
        let fraction_x = f32::from(column - at_x) / f32::from(columns.max(1));
        let fraction_y = f32::from(row - at_y) / f32::from(rows.max(1));
        let image_x = placement.source.0 as f32 + fraction_x * placement.source.2 as f32;
        let image_y = placement.source.1 as f32 + fraction_y * placement.source.3 as f32;
        let x = image_x / image.width.max(1) as f32 * image.page_width;
        let y = image_y / image.height.max(1) as f32 * image.page_height;

        let Some(synctex) = self.synctex.as_ref() else {
            return;
        };
        let Some((file, line)) = synctex.inverse(self.preview.page, x, y) else {
            return;
        };
        if self
            .buffer
            .path()
            .is_none_or(|path| !same_path(path, &file))
        {
            self.open_document(&file, Some(line));
        } else {
            self.cursor = Cursor {
                line: line.min(self.buffer.line_count().saturating_sub(1)),
                col: 0,
            };
        }
        self.focus = Focus::Editor;
        self.goal = None;
        self.anchor = None;
        self.set_message(format!("Line {}", line + 1));
        self.ensure_visible();
        self.dirty = true;
    }

    fn preview_visible(&self) -> bool {
        self.overlay.is_none() && self.inspector.open && self.inspector.tab == InspectorTab::Preview
    }

    fn preview_zoom(&mut self, factor: f32) {
        self.preview.zoom = (self.preview.zoom * factor).clamp(1.0, 8.0);
        self.preview_placement = None;
        if self.preview.zoom <= 1.0 {
            self.request_preview();
        } else if !self.has_crop_image() {
            self.request_crop();
        }
    }

    fn has_crop_image(&self) -> bool {
        self.preview
            .image
            .as_ref()
            .is_some_and(|image| image.scale == RasterScale::Crop(self.crop_width()))
    }

    fn preview_reset(&mut self) {
        self.preview.zoom = 1.0;
        self.preview.pan = (0.5, 0.0);
        self.preview_placement = None;
        self.request_view();
    }

    fn preview_invert(&mut self) {
        self.preview.night = !self.preview.night;
        self.preview_placement = None;
        self.request_view();
    }

    fn preview_page(&mut self, next: bool) {
        if self.preview.pages == 0 {
            return;
        }
        self.preview.page = if next {
            (self.preview.page + 1).min(self.preview.pages - 1)
        } else {
            self.preview.page.saturating_sub(1)
        };
        self.preview.pan = (0.5, 0.0);
        self.preview.zoom = 1.0;
        self.request_preview();
    }

    fn preview_pan(&mut self, dx: f32, dy: f32) {
        if self.preview.zoom <= 1.0 {
            return;
        }
        self.preview.pan.0 = (self.preview.pan.0 + dx).clamp(0.0, 1.0);
        self.preview.pan.1 = (self.preview.pan.1 + dy).clamp(0.0, 1.0);
        self.preview_placement = None;
        if !self.has_crop_image() {
            self.request_crop();
        }
    }

    fn request_view(&mut self) {
        if self.preview.zoom > 1.0 {
            self.request_crop();
        } else {
            self.request_preview();
        }
    }

    /// Request the display-sized page used at fit-page. This is what a turn
    /// uploads, so it stays close to the number of pixels the pane can show.
    fn request_preview(&mut self) {
        self.request_scale(RasterScale::Width(self.proxy_width()));
        self.prefetch_preview();
    }

    /// Request the display-sized crop used when the page is zoomed. The crop
    /// is rendered at the size it occupies on screen, so it keeps the same
    /// sharpness as fit-page instead of jumping to 600 dpi.
    fn request_crop(&mut self) {
        self.request_scale(RasterScale::Crop(self.crop_width()));
    }

    fn request_scale(&mut self, scale: RasterScale) {
        let Some(pdf) = self.preview.pdf.clone() else {
            return;
        };
        let Some(tx) = &self.raster_tx else {
            return;
        };
        self.raster_seq = self.raster_seq.wrapping_add(1);
        self.raster_wait = self.raster_seq;
        self.raster_pending = true;
        let _ = tx.send(RasterRequest {
            id: self.raster_seq,
            pdf,
            hash: self.preview.hash,
            page: self.preview.page,
            scale,
            night: self.preview.night,
            prefetch: false,
        });
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn proxy_width(&self) -> u32 {
        let rect = crate::ui::preview_rect(self);
        let (cell_width, _) = crate::term::cell_size();
        let display = u32::from(rect.width.max(1)) * u32::from(cell_width.max(1));
        (display * PROXY_OVERSAMPLE).clamp(200, 2800)
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn crop_width(&self) -> u32 {
        let base = self.proxy_width();
        let wanted = (f32::from(u16::try_from(base).unwrap_or(u16::MAX))
            * self.preview.zoom.max(1.0))
        .round() as u32;
        wanted.clamp(base, MAX_CROP_WIDTH.max(base))
    }

    /// Warm the raster cache for the pages on either side of the current one.
    /// The worker renders these only while no page is being requested, so a
    /// page turn never waits behind the neighbours.
    fn prefetch_preview(&mut self) {
        let width = self.proxy_width();
        let key = (
            self.preview.hash,
            self.preview.page,
            self.preview.night,
            width,
        );
        if self.prefetch_key == Some(key) || self.preview.pages <= 1 {
            return;
        }
        let Some(pdf) = self.preview.pdf.clone() else {
            return;
        };
        let Some(tx) = &self.prefetch_tx else {
            return;
        };
        self.prefetch_key = Some(key);

        let pages = self.preview.pages;
        let current = self.preview.page;
        for distance in 1..=PREFETCH_PAGES {
            let mut neighbours = [None, None];
            neighbours[0] = current.checked_add(distance).filter(|page| *page < pages);
            neighbours[1] = current.checked_sub(distance);
            for page in neighbours.into_iter().flatten() {
                let _ = tx.send(RasterRequest {
                    id: 0,
                    pdf: pdf.clone(),
                    hash: self.preview.hash,
                    page,
                    scale: RasterScale::Width(width),
                    night: self.preview.night,
                    prefetch: true,
                });
            }
        }
    }

    fn poll_preview(&mut self) {
        while let Ok(result) = self.raster_rx.try_recv() {
            if result.hash != self.preview.hash {
                if result.id == self.raster_wait {
                    self.raster_pending = false;
                }
                continue;
            }
            if !result.prefetch && result.id == self.raster_wait {
                self.raster_pending = false;
            }
            match result.rendered {
                Ok(rendered) => {
                    self.preview.pages = rendered.pages;
                    if result.prefetch
                        || result.page != self.preview.page
                        || result.night != self.preview.night
                    {
                        continue;
                    }
                    self.preview.image = Some(Arc::new(PreviewImage {
                        png: Arc::new(rendered.png),
                        width: rendered.width,
                        height: rendered.height,
                        page_width: rendered.page_width,
                        page_height: rendered.page_height,
                        page: result.page,
                        scale: result.scale,
                        night: result.night,
                    }));
                    self.preview.error = None;
                    self.preview_hidden = false;
                    self.dirty = true;
                }
                Err(error) => {
                    if !result.prefetch
                        && result.page == self.preview.page
                        && result.night == self.preview.night
                    {
                        self.preview.error = Some(error);
                        self.preview_hidden = false;
                        self.dirty = true;
                    }
                }
            }
        }
        self.prefetch_preview();
    }

    fn present_preview(&mut self, out: &mut impl Write) -> std::io::Result<()> {
        if !kitty::available() {
            return Ok(());
        }
        if self.preview_reset {
            kitty::delete_image(out, PREVIEW_IDS[0])?;
            kitty::delete_image(out, PREVIEW_IDS[1])?;
            self.preview_reset = false;
        }
        if !self.preview_visible() || self.preview_hidden {
            if self.preview_placement.take().is_some() {
                kitty::delete_placement(out, PREVIEW_IDS[self.preview_active])?;
            }
            return Ok(());
        }
        let Some(image) = self.preview.image.clone() else {
            return Ok(());
        };
        let rect = crate::ui::preview_rect(self);
        if rect.width < 2 || rect.height < 2 {
            return Ok(());
        }
        let placement = self.preview_geometry(&image, rect);
        if self.preview_placement == Some(placement) {
            return Ok(());
        }

        let active = PREVIEW_IDS[self.preview_active];
        if self.preview_uploaded == Some(placement.upload) {
            // The pixels are the same; only the crop or the cells moved.
            kitty::place(out, active, placement.source, placement.cells, placement.at)?;
            self.preview_placement = Some(placement);
            return Ok(());
        }

        // Draw the new page above the old one first. Flush it so the terminal
        // has it before the old image is touched, then promote it to the
        // ordinary layer and drop the old image.
        let candidate = PREVIEW_IDS[1 - self.preview_active];
        kitty::delete_image(out, candidate)?;
        kitty::upload(out, candidate, &image.png)?;
        kitty::place_at(
            out,
            candidate,
            placement.source,
            placement.cells,
            placement.at,
            2,
        )?;
        out.flush()?;

        if self.preview_placement.take().is_some() {
            kitty::delete_image(out, active)?;
        }
        self.preview_active = 1 - self.preview_active;
        self.preview_uploaded = Some(placement.upload);
        self.preview_placement = Some(placement);
        let promoted = PREVIEW_IDS[self.preview_active];
        kitty::place(
            out,
            promoted,
            placement.source,
            placement.cells,
            placement.at,
        )?;
        out.flush()?;
        Ok(())
    }

    /// Place the editor image after the frame is drawn. The bytes are uploaded
    /// once; resizing only moves the placement.
    fn present_image(&mut self, out: &mut impl Write) -> std::io::Result<()> {
        if !kitty::available() {
            return Ok(());
        }
        // Overlays cover the editor, so the image goes with them.
        if self.overlay.is_some() || self.setup.is_some() {
            if let Some(image) = self.image.as_mut() {
                if image.placement.take().is_some() {
                    kitty::delete_placement(out, IMAGE_ID)?;
                }
            }
            return Ok(());
        }
        if self.image.is_none() {
            if self.image_reset {
                kitty::delete_image(out, IMAGE_ID)?;
                self.image_reset = false;
            }
            return Ok(());
        }
        let area = crate::ui::editor_rect(self);
        let caption_rows = crate::ui::editor::image_caption_rows(self, area.width);
        let rect = ratatui::layout::Rect {
            x: area.x,
            y: area.y + caption_rows,
            width: area.width,
            height: area.height.saturating_sub(caption_rows),
        };
        if rect.width < 2 || rect.height < 2 {
            return Ok(());
        }
        let Some(image) = self.image.as_mut() else {
            return Ok(());
        };
        let Some(placement) = image_geometry(image, rect) else {
            return Ok(());
        };
        if image.placement == Some(placement) {
            return Ok(());
        }
        if image.uploaded_frame != Some(image.frame) {
            kitty::delete_image(out, IMAGE_ID)?;
            kitty::upload_rgba(
                out,
                IMAGE_ID,
                image.width,
                image.height,
                &image.frames[image.frame].rgba,
            )?;
            image.uploaded_frame = Some(image.frame);
            image.placement = None;
        }
        kitty::place(
            out,
            IMAGE_ID,
            (0, 0, image.width, image.height),
            placement.cells,
            placement.at,
        )?;
        image.placement = Some(placement);
        out.flush()
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn preview_geometry(
        &self,
        image: &PreviewImage,
        rect: ratatui::layout::Rect,
    ) -> PreviewPlacement {
        let (cell_width, cell_height) = crate::term::cell_size();
        let cell_width = f32::from(cell_width.max(1));
        let cell_height = f32::from(cell_height.max(1));
        let zoom = self.preview.zoom.max(1.0);
        let source_width = ((image.width as f32) / zoom).round().max(1.0);
        let source_height = ((image.height as f32) / zoom).round().max(1.0);
        let slack_x = (image.width as f32 - source_width).max(0.0);
        let slack_y = (image.height as f32 - source_height).max(0.0);
        let x = (slack_x * self.preview.pan.0.clamp(0.0, 1.0)).round() as u32;
        let y = (slack_y * self.preview.pan.1.clamp(0.0, 1.0)).round() as u32;
        let source = (x, y, source_width as u32, source_height as u32);

        let pane_width = f32::from(rect.width);
        let pane_height = f32::from(rect.height);
        let mut columns = pane_width;
        let mut rows = columns * (source_height / source_width) * (cell_width / cell_height);
        if rows > pane_height {
            rows = pane_height;
            columns = rows * (source_width / source_height) * (cell_height / cell_width);
        }
        let columns = columns.round().clamp(1.0, pane_width).max(1.0) as u16;
        let rows = rows.round().clamp(1.0, pane_height).max(1.0) as u16;
        let at_x = rect.x + (rect.width.saturating_sub(columns)) / 2;
        let at_y = rect.y + (rect.height.saturating_sub(rows)) / 2;

        PreviewPlacement {
            upload: PreviewUpload {
                hash: self.preview.hash,
                page: image.page,
                scale: image.scale,
                night: image.night,
                length: image.png.len(),
            },
            source,
            cells: (columns, rows),
            at: (at_x, at_y),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn handle_overlay_key(&mut self, key: KeyEvent) {
        let bound = self.keymap.lookup(key).map(|spec| spec.id);
        if matches!(self.overlay, Some(Overlay::Palette(_))) && bound == Some(commands::PALETTE)
            || matches!(self.overlay, Some(Overlay::Help(_))) && bound == Some(commands::HELP)
        {
            self.overlay = None;
            return;
        }

        let help_max = self.help_max_scroll();
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };

        let mut close = false;
        let mut refresh = false;
        let mut run = None;
        let mut commit = None;
        let mut file_choice: Option<(FileMode, PathBuf, FileDialogState)> = None;
        let mut confirm_action: Option<ConfirmAction> = None;
        let mut restore_dialog: Option<FileDialogState> = None;
        let mut dirty_request: Option<(DirtyAction, usize)> = None;

        match &mut overlay {
            Overlay::Palette(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Enter => {
                    run = state.entries.get(state.selected).map(|spec| spec.id);
                    close = true;
                }
                KeyCode::Up => state.selected = state.selected.saturating_sub(1),
                KeyCode::Down => {
                    if state.selected + 1 < state.entries.len() {
                        state.selected += 1;
                    }
                }
                KeyCode::PageUp => state.selected = state.selected.saturating_sub(8),
                KeyCode::PageDown => {
                    state.selected =
                        (state.selected + 8).min(state.entries.len().saturating_sub(1));
                }
                KeyCode::Backspace => {
                    state.input.pop();
                    refresh = true;
                }
                KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => {
                    state.input.clear();
                    refresh = true;
                }
                KeyCode::Char(ch)
                    if key.modifiers == KeyModifiers::NONE
                        || key.modifiers == KeyModifiers::SHIFT =>
                {
                    state.input.push(ch);
                    refresh = true;
                }
                _ => {}
            },
            Overlay::Help(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Up => {
                    state.scroll = state.scroll.saturating_sub(1);
                }
                KeyCode::Down => {
                    state.scroll = (state.scroll + 1).min(help_max);
                }
                KeyCode::PageUp => state.scroll = state.scroll.saturating_sub(12),
                KeyCode::PageDown => state.scroll = (state.scroll + 12).min(help_max),
                KeyCode::Home => state.scroll = 0,
                KeyCode::End => state.scroll = help_max,
                _ => {}
            },
            Overlay::Commit(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Enter => {
                    if state.message.trim().is_empty() {
                        self.set_message("Commit message is empty");
                    } else {
                        commit = Some(state.message.clone());
                        close = true;
                    }
                }
                KeyCode::Backspace => {
                    state.message.pop();
                }
                KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => {
                    state.message.clear();
                }
                KeyCode::Char(ch)
                    if key.modifiers == KeyModifiers::NONE
                        || key.modifiers == KeyModifiers::SHIFT =>
                {
                    state.message.push(ch);
                }
                _ => {}
            },
            Overlay::Text(state) => {
                let visible = usize::from(self.height.saturating_mul(3) / 4).saturating_sub(2);
                let max = state.lines.len().saturating_sub(visible);
                match key.code {
                    KeyCode::Esc => close = true,
                    KeyCode::Up => {
                        state.scroll = state.scroll.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        state.scroll = (state.scroll + 1).min(max);
                    }
                    KeyCode::PageUp => state.scroll = state.scroll.saturating_sub(12),
                    KeyCode::PageDown => state.scroll = (state.scroll + 12).min(max),
                    KeyCode::Home => state.scroll = 0,
                    KeyCode::End => state.scroll = max,
                    _ => {}
                }
            }
            Overlay::License(state) => {
                let visible = usize::from(self.height.saturating_mul(3) / 4).saturating_sub(2);
                let max = crate::ui::license::TEXT
                    .lines()
                    .count()
                    .saturating_sub(visible);
                match key.code {
                    KeyCode::Esc => close = true,
                    KeyCode::Char('f') | KeyCode::Enter => {
                        state.full = !state.full;
                        state.scroll = 0;
                    }
                    KeyCode::Up if state.full => {
                        state.scroll = state.scroll.saturating_sub(1);
                    }
                    KeyCode::Down if state.full => {
                        state.scroll = (state.scroll + 1).min(max);
                    }
                    KeyCode::PageUp if state.full => {
                        state.scroll = state.scroll.saturating_sub(12);
                    }
                    KeyCode::PageDown if state.full => {
                        state.scroll = (state.scroll + 12).min(max);
                    }
                    KeyCode::Home if state.full => state.scroll = 0,
                    KeyCode::End if state.full => state.scroll = max,
                    _ => {}
                }
            }
            Overlay::Settings(state) => {
                if self.settings_key(state, key) {
                    close = true;
                }
            }
            Overlay::FileDialog(state) => match key.code {
                KeyCode::Esc => {
                    self.pending_close = false;
                    self.pending_quit = false;
                    close = true;
                }
                KeyCode::Up => state.move_selection(true),
                KeyCode::Down => state.move_selection(false),
                KeyCode::PageUp => state.page(true, 10),
                KeyCode::PageDown => state.page(false, 10),
                KeyCode::Left => state.parent(),
                KeyCode::Tab => {
                    state.complete();
                }
                KeyCode::Backspace => {
                    state.replace_on_type = false;
                    if state.input.pop().is_some() {
                        state.refresh();
                    }
                }
                KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => {
                    state.input.clear();
                    state.refresh();
                }
                KeyCode::Char(ch)
                    if key.modifiers == KeyModifiers::NONE
                        || key.modifiers == KeyModifiers::SHIFT =>
                {
                    if state.replace_on_type {
                        state.input.clear();
                        state.replace_on_type = false;
                    }
                    state.input.push(ch);
                }
                KeyCode::Enter => {
                    if state.input.trim().is_empty() {
                        if !state.enter_selected() {
                            if let Some(path) = state.target() {
                                file_choice = Some((state.mode, path, state.clone()));
                            }
                        }
                    } else if let Some(path) = state.target() {
                        if path.is_dir() {
                            state.directory = path;
                            state.input.clear();
                            state.refresh();
                        } else if matches!(
                            state.mode,
                            FileMode::SaveAs
                                | FileMode::NewFile
                                | FileMode::NewFolder
                                | FileMode::Rename
                        ) && !state.input_is_simple()
                        {
                            self.set_message("Use a name without path separators");
                        } else {
                            file_choice = Some((state.mode, path, state.clone()));
                        }
                    }
                }
                _ => {}
            },
            Overlay::Confirm(state) => match key.code {
                KeyCode::Esc => {
                    restore_dialog.clone_from(&state.return_to);
                    close = true;
                }
                KeyCode::Enter => {
                    confirm_action = Some(state.action.clone());
                    close = true;
                }
                _ => {}
            },
            Overlay::Buffers(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Up => state.selected = state.selected.saturating_sub(1),
                KeyCode::Down => {
                    let last = self.buffers.len();
                    state.selected = (state.selected + 1).min(last);
                }
                KeyCode::Enter => {
                    let selected = state.selected;
                    if selected == 0 {
                        close = true;
                    } else {
                        self.switch_buffer_index(selected);
                        close = true;
                    }
                }
                _ => {}
            },
            Overlay::Recovery(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Up => state.selected = state.selected.saturating_sub(1),
                KeyCode::Down => {
                    state.selected =
                        (state.selected + 1).min(state.entries.len().saturating_sub(1));
                }
                KeyCode::Enter => {
                    if let Some(snapshot) = state.entries.get(state.selected).cloned() {
                        self.recover_snapshot(&snapshot);
                        close = true;
                    }
                }
                KeyCode::Char('a') => {
                    let entries = state.entries.clone();
                    if entries.is_empty() {
                        close = true;
                    } else {
                        self.recover_all(&entries);
                        close = true;
                    }
                }
                KeyCode::Char('d') => {
                    if let Some(snapshot) = state.entries.get(state.selected).cloned() {
                        recovery::remove(&self.recovery_dir(), &snapshot);
                        state.entries.remove(state.selected);
                        state.selected = state.selected.min(state.entries.len().saturating_sub(1));
                        close = state.entries.is_empty();
                    }
                }
                KeyCode::Char('D') => {
                    self.discard_all_recovery();
                    state.entries.clear();
                    close = true;
                }
                _ => {}
            },
            Overlay::Dirty(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Left | KeyCode::Up => {
                    state.selected = state.selected.saturating_sub(1);
                }
                KeyCode::Right | KeyCode::Down | KeyCode::Tab => {
                    state.selected = (state.selected + 1).min(2);
                }
                KeyCode::Enter => {
                    dirty_request = Some((state.action, state.selected));
                    close = true;
                }
                KeyCode::Char('s') => {
                    dirty_request = Some((state.action, 0));
                    close = true;
                }
                KeyCode::Char('d') => {
                    dirty_request = Some((state.action, 1));
                    close = true;
                }
                _ => {}
            },
            Overlay::Replace(state) => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Enter => {
                    let done = self.replace_current(state);
                    if done {
                        self.set_message(format!("Replaced {}", state.replaced));
                        close = true;
                    }
                }
                KeyCode::Char('n') | KeyCode::Right => {
                    let done = self.skip_replace(state);
                    if done {
                        self.set_message(format!("Replaced {}", state.replaced));
                        close = true;
                    }
                }
                KeyCode::Char('a') => {
                    let count = self.replace_remaining(state);
                    self.set_message(format!(
                        "Replaced {count} remaining, {} total",
                        state.replaced
                    ));
                    close = true;
                }
                _ => {}
            },
            Overlay::ResetKeys => match key.code {
                KeyCode::Esc => close = true,
                KeyCode::Enter => {
                    self.reset_keys_now();
                    close = true;
                }
                _ => {}
            },
        }

        if close {
            self.overlay = None;
        } else {
            self.overlay = Some(overlay);
        }
        if let Some(dialog) = restore_dialog {
            self.overlay = Some(Overlay::FileDialog(dialog));
        }
        if let Some((action, choice)) = dirty_request {
            self.dirty_choice(action, choice);
        }
        if let Some((mode, path, dialog)) = file_choice {
            self.overlay = None;
            match mode {
                FileMode::Open => {
                    self.open_document(&path, None);
                    self.focus = Focus::Editor;
                }
                FileMode::SaveAs => {
                    if path.exists() {
                        self.overlay = Some(Overlay::Confirm(ConfirmState {
                            subject: format!("{} already exists.", path.display()),
                            detail: "This replaces the existing file.".to_string(),
                            action: ConfirmAction::Overwrite(path),
                            return_to: Some(dialog),
                        }));
                    } else {
                        self.save_buffer_to(&path);
                    }
                }
                FileMode::NewFile => self.create_file(&path),
                FileMode::NewFolder => self.create_folder(&path),
                FileMode::Rename => {
                    if let Some(source) = dialog.source {
                        self.request_rename(&source, &path);
                    }
                }
            }
        }
        if let Some(action) = confirm_action {
            match action {
                ConfirmAction::Overwrite(path) => self.save_buffer_to(&path),
                ConfirmAction::Delete(path) => self.delete_path(&path),
                ConfirmAction::Rename { from, to } => self.confirm_rename(&from, &to),
            }
        }
        if refresh {
            self.refresh_palette();
        }
        if let Some(id) = run {
            self.dispatch(id);
        }
        if let Some(message) = commit {
            if let Some(tx) = &self.git_tx {
                let _ = tx.send(GitRequest::Commit {
                    root: self.git_root(),
                    message,
                });
                self.set_message("Committing...");
            }
        }
    }

    fn open_palette(&mut self) {
        self.overlay = Some(Overlay::Palette(PaletteState {
            input: String::new(),
            selected: 0,
            entries: Vec::new(),
        }));
        self.refresh_palette();
    }

    fn refresh_palette(&mut self) {
        let Some(Overlay::Palette(state)) = &mut self.overlay else {
            return;
        };
        let query = state.input.to_lowercase();
        state.entries = REGISTRY
            .iter()
            .filter(|spec| !matches!(spec.category, Category::Navigate | Category::Select))
            .filter(|spec| {
                query.is_empty()
                    || fuzzy(&spec.title.to_lowercase(), &query)
                    || fuzzy(spec.id, &query)
            })
            .collect();
        if state.selected >= state.entries.len() {
            state.selected = state.entries.len().saturating_sub(1);
        }
    }

    /// Handle a key on the Settings card. Returns true when the card closes.
    #[allow(clippy::too_many_lines)]
    fn settings_key(&mut self, state: &mut SettingsState, key: KeyEvent) -> bool {
        if let Some(id) = state.capture.clone() {
            if key.code == KeyCode::Esc {
                state.capture = None;
                self.set_message("Key capture cancelled");
                return false;
            }
            let chord = commands::Chord::new(key.code, key.modifiers);
            let text = crate::commands::keymap::format_chord(chord).to_ascii_lowercase();
            self.config.keys.retain(|_, command| command != &id);
            self.config.keys.insert(text.clone(), id.clone());
            self.keymap = self.config.keymap();
            state.capture = None;
            self.persist_settings();
            self.set_message(format!("{id} is now bound to {text}"));
            return false;
        }

        match key.code {
            KeyCode::Esc => return true,
            KeyCode::Tab => {
                state.tab = (state.tab + 1) % 5;
                state.scroll = 0;
                state.field = 0;
                return false;
            }
            KeyCode::BackTab => {
                state.tab = (state.tab + 4) % 5;
                state.scroll = 0;
                state.field = 0;
                return false;
            }
            _ => {}
        }

        if state.tab == 0 && key.code == KeyCode::Char('g') {
            match webbrowser::open(crate::ui::settings::GITHUB_URL) {
                Ok(()) => self.set_message("Opening GitHub"),
                Err(error) => self.set_message(format!("Cannot open the browser: {error}")),
            }
            return false;
        }

        match state.tab {
            1 => {
                match key.code {
                    KeyCode::Up => {
                        state.field = state.field.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        state.field = (state.field + 1).min(6);
                    }
                    KeyCode::Left | KeyCode::Right => {
                        let forward = key.code == KeyCode::Right;
                        match state.field {
                            0 => {
                                self.config.editor.tab_width = if forward {
                                    (self.config.editor.tab_width + 1).min(16)
                                } else {
                                    self.config.editor.tab_width.saturating_sub(1).max(1)
                                };
                                self.rebuild_wrap();
                                self.ensure_visible();
                            }
                            1 => {
                                self.config.editor.scrolloff = if forward {
                                    (self.config.editor.scrolloff + 1).min(20)
                                } else {
                                    self.config.editor.scrolloff.saturating_sub(1)
                                };
                            }
                            2 => self.config.editor.suggestions = !self.config.editor.suggestions,
                            3 => self.config.editor.ghost_text = !self.config.editor.ghost_text,
                            4 => self.config.editor.auto_save = !self.config.editor.auto_save,
                            5 => self.config.editor.recovery = !self.config.editor.recovery,
                            _ => {
                                self.config.editor.auto_save_ms = if forward {
                                    (self.config.editor.auto_save_ms + 250).min(30_000)
                                } else {
                                    self.config.editor.auto_save_ms.saturating_sub(250).max(500)
                                };
                            }
                        }
                    }
                    KeyCode::Enter => match state.field {
                        2 => self.config.editor.suggestions = !self.config.editor.suggestions,
                        3 => self.config.editor.ghost_text = !self.config.editor.ghost_text,
                        4 => self.config.editor.auto_save = !self.config.editor.auto_save,
                        5 => self.config.editor.recovery = !self.config.editor.recovery,
                        _ => {}
                    },
                    _ => {}
                }
                if !self.config.editor.suggestions {
                    self.completion = None;
                }
                self.persist_settings();
            }
            2 => {
                match key.code {
                    KeyCode::Up => {
                        state.field = state.field.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        state.field = (state.field + 1).min(1);
                    }
                    KeyCode::Left | KeyCode::Right => {
                        let forward = key.code == KeyCode::Right;
                        match state.field {
                            0 => {
                                self.config.build.auto = forward;
                                if !self.config.build.auto {
                                    self.build_due = None;
                                }
                            }
                            _ => {
                                self.config.build.delay_ms = if forward {
                                    (self.config.build.delay_ms + 50).min(5000)
                                } else {
                                    self.config.build.delay_ms.saturating_sub(50).max(50)
                                };
                            }
                        }
                    }
                    KeyCode::Enter if state.field == 0 => {
                        self.config.build.auto = !self.config.build.auto;
                        if !self.config.build.auto {
                            self.build_due = None;
                        }
                    }
                    _ => {}
                }
                self.persist_settings();
            }
            3 => match key.code {
                KeyCode::Left => self.cycle_theme(false),
                KeyCode::Right | KeyCode::Enter => self.cycle_theme(true),
                _ => {}
            },
            4 => match key.code {
                KeyCode::Up => {
                    state.selected = state.selected.saturating_sub(1);
                    state.scroll = state.scroll.saturating_sub(1);
                }
                KeyCode::Down => {
                    state.selected = (state.selected + 1).min(REGISTRY.len().saturating_sub(1));
                    state.scroll = state.scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    state.selected = state.selected.saturating_sub(8);
                    state.scroll = state.scroll.saturating_sub(8);
                }
                KeyCode::PageDown => {
                    state.selected = (state.selected + 8).min(REGISTRY.len().saturating_sub(1));
                    state.scroll = state.scroll.saturating_add(8);
                }
                KeyCode::Enter => {
                    if let Some(spec) = REGISTRY.get(state.selected) {
                        state.capture = Some(spec.id.to_string());
                    }
                }
                _ => {}
            },
            _ => {}
        }
        false
    }

    fn reset_keys_now(&mut self) {
        self.config.keys.clear();
        self.keymap = self.config.keymap();
        self.persist_settings();
        self.set_message("Keybindings reset to defaults");
    }

    fn persist_settings(&mut self) {
        if !self.persist {
            self.set_message("Settings applied");
            return;
        }
        match self.config.save() {
            Ok(()) => self.set_message("Settings saved"),
            Err(error) => self.set_message(format!("Cannot save settings: {error}")),
        }
    }

    fn apply_theme(&mut self) {
        let name = self.config.theme.name.clone();
        self.theme = theme::by_name(&name);
        self.syntax = SyntaxCache::new(&name);
        self.request_logo();
        self.prepare();
        self.dirty = true;
    }

    fn cycle_theme(&mut self, forward: bool) {
        let count = theme::NAMES.len();
        let current = theme::NAMES
            .iter()
            .position(|name| *name == self.config.theme.name)
            .unwrap_or(0);
        let next = if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        };
        self.config.theme.name = theme::NAMES[next].to_string();
        self.apply_theme();
        self.persist_settings();
    }

    fn open_settings(&mut self) {
        self.overlay = Some(Overlay::Settings(SettingsState::default()));
        self.request_logo();
    }

    /// Typeset the logo in the current accent, once per accent per process.
    fn request_logo(&mut self) {
        let accent = theme::accent_rgb(&self.theme);
        if self.logo.as_ref().is_some_and(|logo| logo.accent == accent) {
            return;
        }
        if !self.persist || !kitty::available() || self.logo_rx.is_some() {
            return;
        }
        self.logo = None;
        self.logo_pending = true;
        let (tx, rx) = mpsc::channel();
        self.logo_rx = Some(rx);
        std::thread::spawn(move || {
            let current = crate::ui::logo::cached(accent);
            let _ = tx.send(current);
            crate::ui::logo::preload(accent);
        });
    }

    fn poll_logo(&mut self) {
        let Some(rx) = &self.logo_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(logo) => {
                self.logo = logo;
                self.logo_pending = false;
                self.logo_rx = None;
                // The theme may have changed while this was typesetting.
                self.request_logo();
                self.dirty = true;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.logo_pending = false;
                self.logo_rx = None;
            }
        }
    }

    /// Place the typeset logo over the About card once it is ready.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn present_logo(&mut self, out: &mut impl Write) -> std::io::Result<()> {
        if !kitty::available() {
            return Ok(());
        }
        let Some(rect) = crate::ui::settings::about_logo_rect(self) else {
            if self.logo_placed {
                kitty::delete_image(out, LOGO_ID)?;
                self.logo_placed = false;
                self.logo_placement = None;
            }
            return Ok(());
        };
        let Some(logo) = self.logo.clone() else {
            if self.logo_placed {
                kitty::delete_image(out, LOGO_ID)?;
                self.logo_placed = false;
                self.logo_placement = None;
            }
            return Ok(());
        };
        let (cell_width, cell_height) = crate::term::cell_size();
        let cell_width = f32::from(cell_width.max(1));
        let cell_height = f32::from(cell_height.max(1));
        let max_columns = f32::from(rect.width.saturating_sub(2).max(1)).min(30.0);
        let scale = ((max_columns * cell_width) / logo.width as f32)
            .min((f32::from(rect.height) * cell_height) / logo.height as f32);
        let columns = ((logo.width as f32 * scale) / cell_width)
            .round()
            .clamp(1.0, f32::from(rect.width.max(1)));
        let rows = ((logo.height as f32 * scale) / cell_height)
            .round()
            .clamp(1.0, f32::from(rect.height.max(1)));
        let placement = ImagePlacement {
            cells: (columns as u16, rows as u16),
            at: (
                rect.x + rect.width.saturating_sub(columns as u16) / 2,
                rect.y + rect.height.saturating_sub(rows as u16) / 2,
            ),
        };
        if self.logo_placement == Some(placement) {
            return Ok(());
        }
        if !self.logo_placed {
            kitty::delete_image(out, LOGO_ID)?;
            kitty::upload_rgba(out, LOGO_ID, logo.width, logo.height, &logo.rgba)?;
            self.logo_placed = true;
        }
        kitty::place(
            out,
            LOGO_ID,
            (0, 0, logo.width, logo.height),
            placement.cells,
            placement.at,
        )?;
        self.logo_placement = Some(placement);
        out.flush()
    }

    fn open_help(&mut self) {
        self.overlay = Some(Overlay::Help(HelpState::default()));
    }

    fn help_max_scroll(&self) -> usize {
        let lines = crate::ui::help::content(&self.keymap).len();
        let area = ratatui::layout::Rect::new(0, 0, self.width, self.height);
        let card = card::centred(area, 84, area.height.saturating_mul(3) / 4);
        lines.saturating_sub(usize::from(card.height.saturating_sub(2)))
    }

    pub fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref()
    }

    fn handle_prompt_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.prompt = None,
            KeyCode::Enter => self.finish_prompt(),
            KeyCode::Backspace => {
                if let Some(prompt) = &mut self.prompt {
                    prompt.select_all = false;
                    prompt.input.pop();
                }
            }
            KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => {
                if let Some(prompt) = &mut self.prompt {
                    prompt.input.clear();
                }
            }
            KeyCode::Char(ch)
                if key.modifiers == KeyModifiers::NONE || key.modifiers == KeyModifiers::SHIFT =>
            {
                if let Some(prompt) = &mut self.prompt {
                    if prompt.select_all {
                        prompt.input.clear();
                        prompt.select_all = false;
                    }
                    prompt.input.push(ch);
                }
            }
            _ => {}
        }
    }

    fn open_find_prompt(&mut self) {
        self.prompt = Some(Prompt {
            label: "Find: ",
            input: self.last_search.clone(),
            action: PromptAction::Find,
            query: String::new(),
            select_all: !self.last_search.is_empty(),
        });
    }

    fn open_replace_prompt(&mut self) {
        self.prompt = Some(Prompt {
            label: "Replace: ",
            input: self.last_search.clone(),
            action: PromptAction::ReplaceQuery,
            query: String::new(),
            select_all: !self.last_search.is_empty(),
        });
    }

    fn find_again(&mut self, forward: bool) {
        if self.last_search.is_empty() {
            self.open_find_prompt();
            return;
        }
        let query = self.last_search.clone();
        let from = self.cursor.char_index(&self.buffer);
        let text = self.buffer.text();
        let found = if forward {
            search::find_from(&text, &query, from)
        } else {
            search::find_back_from(&text, &query, from.saturating_sub(1))
        };
        let Some(found) = found else {
            self.set_message(format!("Not found: {query}"));
            return;
        };
        let anchor = self.cursor_at_char(found);
        self.anchor = Some(anchor);
        self.cursor = self.cursor_at_char(found + query.chars().count());
        self.goal = None;
        self.ensure_visible();
        self.set_message(format!("Found \"{query}\""));
    }

    fn start_replace(&mut self, query: String, replacement: String) {
        if query.is_empty() {
            self.set_message("No search term");
            return;
        }
        let origin = self.cursor.char_index(&self.buffer);
        let text = self.buffer.text();
        let Some(next) = search::find_from(&text, &query, origin) else {
            self.set_message(format!("Not found: {query}"));
            return;
        };
        self.last_search.clone_from(&query);
        self.overlay = Some(Overlay::Replace(ReplaceState {
            query,
            replacement,
            next: Some(next),
            origin,
            replaced: 0,
        }));
        self.dirty = true;
    }

    fn replace_current(&mut self, state: &mut ReplaceState) -> bool {
        let Some(start) = state.next else {
            return true;
        };
        let query_len = state.query.chars().count();
        let end = start + query_len;
        if self.buffer.text_range(start, end) != state.query {
            state.next = search::find_from(&self.buffer.text(), &state.query, start + 1);
            return state.next.is_none();
        }
        let before = self.cursor;
        self.buffer.remove(start, end);
        self.buffer.insert(start, &state.replacement);
        let after = self.cursor_at_char(start + state.replacement.chars().count());
        self.cursor = after;
        self.anchor = None;
        self.record(
            start,
            state.query.clone(),
            state.replacement.clone(),
            before,
            after,
            Group::Other,
        );
        state.replaced += 1;
        let next = search::find_from(
            &self.buffer.text(),
            &state.query,
            start + state.replacement.chars().count(),
        );
        state.next = next.filter(|next| *next > start);
        self.goal = None;
        self.ensure_visible();
        self.schedule_build();
        self.schedule_completion();
        self.schedule_failure_safety();
        self.dirty = true;
        state.next.is_none()
    }

    fn skip_replace(&mut self, state: &mut ReplaceState) -> bool {
        let Some(start) = state.next else {
            return true;
        };
        let next = search::find_from(
            &self.buffer.text(),
            &state.query,
            start + state.query.chars().count(),
        );
        state.next = next.filter(|next| *next > start);
        state.next.is_none()
    }

    fn replace_remaining(&mut self, state: &mut ReplaceState) -> usize {
        let count = self.replace_all(&state.query, &state.replacement);
        state.replaced += count;
        state.next = None;
        count
    }

    fn open_prompt(&mut self, action: PromptAction, label: &'static str) {
        self.prompt = Some(Prompt {
            label,
            input: String::new(),
            action,
            query: String::new(),
            select_all: false,
        });
    }

    fn finish_prompt(&mut self) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        match prompt.action {
            PromptAction::Find => {
                if prompt.input.is_empty() {
                    self.set_message("No search term");
                } else {
                    self.last_search.clone_from(&prompt.input);
                    self.find_next(&prompt.input);
                }
            }
            PromptAction::ReplaceQuery => {
                if prompt.input.is_empty() {
                    self.set_message("No search term");
                    return;
                }
                self.prompt = Some(Prompt {
                    label: "Replace with: ",
                    input: String::new(),
                    action: PromptAction::ReplaceWhole,
                    query: prompt.input,
                    select_all: false,
                });
            }
            PromptAction::ReplaceWhole => {
                self.start_replace(prompt.query, prompt.input);
            }
            PromptAction::FileFilter => {
                self.workspace.set_filter(prompt.input);
            }
        }
    }

    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        let start = self.buffer.char_index(anchor.line, anchor.col);
        let end = self.buffer.char_index(self.cursor.line, self.cursor.col);
        if start == end {
            None
        } else {
            Some((start.min(end), start.max(end)))
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection_range()
            .map(|(start, end)| self.buffer.text_range(start, end))
    }

    fn begin_selection(&mut self) {
        if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
    }

    pub fn clear_selection(&mut self) {
        self.anchor = None;
    }

    fn select_all(&mut self) {
        self.anchor = Some(Cursor { line: 0, col: 0 });
        self.cursor.move_to_end(&self.buffer);
        self.goal = None;
        self.set_message("Selected all");
    }

    fn copy(&mut self) {
        let text = self
            .selected_text()
            .unwrap_or_else(|| self.buffer.line_str(self.cursor.line));
        if text.is_empty() {
            self.set_message("Nothing to copy");
            return;
        }
        self.clipboard.clone_from(&text);
        system_copy(&text);
        self.set_message("Copied");
    }

    fn cut(&mut self) {
        let before = self.cursor;
        let (start, end) = if let Some(range) = self.selection_range() {
            range
        } else {
            let line = self.cursor.line;
            let start = self.buffer.line_start_char(line);
            let end = if line + 1 < self.buffer.line_count() {
                self.buffer.line_start_char(line + 1)
            } else {
                self.buffer.len_chars()
            };
            (start, end)
        };

        if start >= end {
            self.set_message("Nothing to cut");
            return;
        }

        let removed = self.buffer.text_range(start, end);
        self.clipboard.clone_from(&removed);
        system_copy(&removed);
        self.buffer.remove(start, end);

        let after = self.cursor_at_char(start);
        self.cursor = after;
        self.anchor = None;
        self.goal = None;
        self.record(start, removed, String::new(), before, after, Group::Other);
        self.rebuild_wrap();
        self.ensure_visible();
        self.schedule_build();
        self.set_message("Cut");
    }

    fn paste(&mut self) {
        let text = system_paste()
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.clipboard.clone());
        if text.is_empty() {
            self.set_message("Nothing to paste");
            return;
        }
        self.clipboard.clone_from(&text);
        self.insert_text(&text, Group::Insert);
        self.set_message("Pasted");
    }

    fn find_next(&mut self, query: &str) {
        let text = self.buffer.text();
        let from = self.cursor.char_index(&self.buffer);
        let Some(found) = search::find_from(&text, query, from) else {
            self.set_message("Not found");
            return;
        };
        let anchor = self.cursor_at_char(found);
        let cursor = self.cursor_at_char(found + query.chars().count());
        self.anchor = Some(anchor);
        self.cursor = cursor;
        self.goal = None;
        self.ensure_visible();
        self.set_message(format!("Found \"{query}\""));
    }

    fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        if query.is_empty() {
            return 0;
        }
        let old = self.buffer.text();
        let (new, count) = search::replace_all(&old, query, replacement);
        if count == 0 {
            return 0;
        }

        let before = self.cursor;
        let total = self.buffer.len_chars();
        self.buffer.remove(0, total);
        self.buffer.insert(0, &new);
        let after = self.cursor_at_char(0);
        self.cursor = after;
        self.anchor = None;
        self.record(0, old, new, before, after, Group::Other);
        self.rebuild_wrap();
        self.ensure_visible();
        self.schedule_build();
        self.schedule_failure_safety();
        self.completion_dismissed = None;
        self.refresh_completion();
        count
    }

    fn page_rows(&self) -> usize {
        self.editor_rows().saturating_sub(2).max(1)
    }

    fn cursor_at_char(&self, char_idx: usize) -> Cursor {
        let line = self.buffer.line_of_char(char_idx);
        Cursor {
            line,
            col: self.buffer.col_of_char(char_idx),
        }
    }

    fn record(
        &mut self,
        at: usize,
        removed: String,
        inserted: String,
        cursor_before: Cursor,
        cursor_after: Cursor,
        group: Group,
    ) {
        self.history.record(Transaction {
            edits: vec![Edit {
                at,
                removed,
                inserted,
            }],
            cursor_before,
            cursor_after,
            group,
        });
    }

    fn insert_text(&mut self, text: &str, group: Group) {
        self.insert_text_with_cursor(text, group, None);
    }

    fn insert_text_with_cursor(&mut self, text: &str, group: Group, cursor: Option<usize>) {
        if text.is_empty() {
            return;
        }
        let before = self.cursor;
        let (at, removed) = if let Some((start, end)) = self.selection_range() {
            let removed = self.buffer.text_range(start, end);
            self.buffer.remove(start, end);
            (start, removed)
        } else {
            (self.cursor.char_index(&self.buffer), String::new())
        };

        self.buffer.insert(at, text);
        let cursor_at = at + cursor.unwrap_or_else(|| text.chars().count());
        let after = self.cursor_at_char(cursor_at);
        self.cursor = after;
        self.anchor = None;
        self.record(at, removed, text.to_string(), before, after, group);
        self.goal = None;
        self.ensure_visible();
        self.schedule_build();
        self.schedule_completion();
        self.schedule_failure_safety();
        self.completion_dismissed = None;
        self.refresh_completion();
        self.dirty = true;
    }

    /// Type a character, pairing delimiters and stepping over closers.
    fn type_character(&mut self, ch: char) {
        if !matches!(ch, '$' | '{' | '}' | '[' | ']' | '(' | ')') {
            self.insert_text(&ch.to_string(), Group::Typing);
            return;
        }
        let line = self.buffer.line_str(self.cursor.line);
        let chars: Vec<char> = line.chars().collect();
        let col = self.cursor.col.min(chars.len());
        let before: String = chars[..col].iter().collect();
        let after: String = chars[col..].iter().collect();
        let editable = pair::editable(&self.buffer.text(), self.cursor.char_index(&self.buffer));
        let action = pair::typed(
            ch,
            &before,
            &after,
            editable,
            self.selection_range().is_some(),
        );
        match action {
            Some(pair::Action::Insert { text, cursor }) => {
                self.insert_text_with_cursor(&text, Group::Typing, Some(cursor));
            }
            Some(pair::Action::Replace {
                before,
                after,
                text,
                cursor,
            }) => self.replace_at_cursor(before, after, &text, cursor),
            Some(pair::Action::StepOver(count)) => {
                for _ in 0..count {
                    self.cursor.move_right(&self.buffer);
                }
                self.goal = None;
                self.ensure_visible();
                self.completion_dismissed = None;
                self.refresh_completion();
                self.dirty = true;
            }
            None => self.insert_text(&ch.to_string(), Group::Typing),
        }
    }

    /// Replace characters on either side of the cursor as one edit.
    fn replace_at_cursor(&mut self, before: usize, after: usize, text: &str, cursor: usize) {
        let before_cursor = self.cursor;
        let at = self.cursor.char_index(&self.buffer);
        let start = at.saturating_sub(before);
        let end = (at + after).min(self.buffer.len_chars());
        let removed = self.buffer.text_range(start, end);
        self.buffer.remove(start, end);
        self.buffer.insert(start, text);
        self.cursor = self.cursor_at_char(start + cursor);
        self.anchor = None;
        self.record(
            start,
            removed,
            text.to_string(),
            before_cursor,
            self.cursor,
            Group::Typing,
        );
        self.goal = None;
        self.ensure_visible();
        self.schedule_build();
        self.schedule_completion();
        self.schedule_failure_safety();
        self.completion_dismissed = None;
        self.refresh_completion();
        self.dirty = true;
    }

    /// Enter after `\begin{...}` opens the body and supplies the closing tag.
    fn smart_newline(&mut self) {
        let line = self.buffer.line_str(self.cursor.line);
        if let Some(environment) = complete::environment_just_opened(&line, self.cursor.col) {
            let indent = self.current_indent();
            let inner = format!("{indent}  ");
            let item = if matches!(
                environment.as_str(),
                "itemize" | "enumerate" | "description"
            ) {
                "\\item "
            } else {
                ""
            };
            let closing = format!("{indent}\\end{{{environment}}}");
            let text = format!("\n{inner}{item}\n{closing}");
            let offset = 1 + inner.chars().count() + item.chars().count();
            self.insert_text_with_cursor(&text, Group::Insert, Some(offset));
            return;
        }
        let indent = self.current_indent();
        self.insert_text(&format!("\n{indent}"), Group::Insert);
    }

    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selection_range() else {
            return false;
        };
        let before = self.cursor;
        let removed = self.buffer.text_range(start, end);
        self.buffer.remove(start, end);
        let after = self.cursor_at_char(start);
        self.cursor = after;
        self.anchor = None;
        self.record(start, removed, String::new(), before, after, Group::Other);
        self.goal = None;
        self.ensure_visible();
        self.schedule_build();
        self.schedule_failure_safety();
        self.completion_dismissed = None;
        self.refresh_completion();
        self.dirty = true;
        true
    }

    fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let before = self.cursor;
        let (at, removed, after) = if self.cursor.col > 0 {
            let line = self.buffer.line_str(self.cursor.line);
            let prev = text::prev_grapheme(&line, self.cursor.col);
            let removed = text::slice_chars(&line, prev, self.cursor.col);
            (
                self.buffer.char_index(self.cursor.line, prev),
                removed,
                Cursor {
                    line: self.cursor.line,
                    col: prev,
                },
            )
        } else if self.cursor.line > 0 {
            let previous_line = self.cursor.line - 1;
            let previous_end = self.buffer.line_start_char(previous_line)
                + self.buffer.line_char_len(previous_line);
            let line_start = self.buffer.line_start_char(self.cursor.line);
            (
                previous_end,
                self.buffer.text_range(previous_end, line_start),
                Cursor {
                    line: previous_line,
                    col: self.buffer.line_char_len(previous_line),
                },
            )
        } else {
            return;
        };

        self.buffer.remove(at, at + removed.chars().count());
        self.cursor = after;
        self.record(at, removed, String::new(), before, after, Group::Backspace);
        self.goal = None;
        self.ensure_visible();
        self.schedule_build();
        self.schedule_failure_safety();
        self.completion_dismissed = None;
        self.refresh_completion();
        self.dirty = true;
    }

    fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }
        let line_length = self.buffer.line_char_len(self.cursor.line);
        let (at, removed) = if self.cursor.col < line_length {
            let line = self.buffer.line_str(self.cursor.line);
            let next = text::next_grapheme(&line, self.cursor.col);
            (
                self.buffer.char_index(self.cursor.line, self.cursor.col),
                text::slice_chars(&line, self.cursor.col, next),
            )
        } else if self.cursor.line + 1 < self.buffer.line_count() {
            let at = self.buffer.char_index(self.cursor.line, line_length);
            let next_start = self.buffer.line_start_char(self.cursor.line + 1);
            (at, self.buffer.text_range(at, next_start))
        } else {
            return;
        };

        self.buffer.remove(at, at + removed.chars().count());
        let cursor = self.cursor;
        self.record(at, removed, String::new(), cursor, cursor, Group::Delete);
        self.ensure_visible();
        self.schedule_build();
        self.schedule_failure_safety();
        self.completion_dismissed = None;
        self.refresh_completion();
        self.dirty = true;
    }

    fn current_indent(&self) -> String {
        self.buffer
            .line_str(self.cursor.line)
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect()
    }

    fn new_buffer(&mut self) {
        if self.image.take().is_some() {
            self.image_reset = true;
        }
        let reuse = self.buffer.path().is_none()
            && self.buffer.text().is_empty()
            && !self.buffer.modified();
        if !reuse {
            let previous = self.stash_active();
            self.buffers.push(previous);
        }
        self.untitled_seq = self.untitled_seq.saturating_add(1);
        let name = if self.untitled_seq == 1 {
            "untitled".to_string()
        } else {
            format!("untitled {}", self.untitled_seq)
        };
        self.buffer = Buffer::new();
        self.buffer.set_name(Some(name));
        self.history = History::new();
        self.cursor = Cursor::new();
        self.scroll = 0;
        self.anchor = None;
        self.goal = None;
        self.active_stamp = None;
        self.focus = Focus::Editor;
        self.rebuild_wrap();
        self.ensure_visible();
        self.prepare();
        self.save_session();
        self.schedule_completion();
        self.dirty = true;
    }

    fn close_buffer(&mut self) {
        if self.image.take().is_some() {
            self.image_reset = true;
            self.focus = Focus::Editor;
            if let Some(document) = self.buffers.pop() {
                self.apply_document(document);
            }
            self.dirty = true;
            return;
        }
        if self.buffer.modified() {
            let name = self.buffer.display_name();
            self.overlay = Some(Overlay::Dirty(DirtyState {
                action: DirtyAction::Close,
                subject: format!("{name} has unsaved changes."),
                detail: "Save before closing?".to_string(),
                selected: 0,
            }));
            self.dirty = true;
            return;
        }
        self.finish_close();
    }

    fn finish_close(&mut self) {
        self.remove_snapshot_active();
        if self.image.take().is_some() {
            self.image_reset = true;
        }
        if let Some(document) = self.buffers.pop() {
            self.apply_document(document);
            if let Some(path) = self.buffer.path().map(PathBuf::from) {
                self.workspace.expand_to(&path);
            }
            self.rebuild_outline();
            self.request_gutter();
        } else {
            self.untitled_seq = self.untitled_seq.saturating_add(1);
            let name = if self.untitled_seq == 1 {
                "untitled".to_string()
            } else {
                format!("untitled {}", self.untitled_seq)
            };
            self.buffer = Buffer::new();
            self.buffer.set_name(Some(name));
            self.history = History::new();
            self.cursor = Cursor::new();
            self.scroll = 0;
            self.anchor = None;
            self.goal = None;
            self.active_stamp = None;
            self.buffer.set_modified(false);
            self.rebuild_wrap();
            self.ensure_visible();
            self.prepare();
        }
        self.focus = Focus::Editor;
        self.save_session();
        self.schedule_completion();
        self.dirty = true;
    }

    fn close_active_for_save(&mut self) {
        if self.pending_close {
            self.pending_close = false;
            self.finish_close();
        }
        if self.pending_quit {
            self.pending_quit = false;
            self.save_all_for_quit();
        }
    }

    fn cycle_buffer(&mut self, forward: bool) {
        if self.buffers.is_empty() {
            self.set_message("No other open buffers");
            return;
        }
        let document = if forward {
            self.buffers.remove(0)
        } else {
            self.buffers.pop().unwrap_or_else(|| self.stash_active())
        };
        let previous = self.stash_active();
        if forward {
            self.buffers.push(previous);
        } else {
            self.buffers.insert(0, previous);
        }
        self.show_document(document);
    }

    fn open_buffer_list(&mut self) {
        self.overlay = Some(Overlay::Buffers(BufferListState::default()));
        self.dirty = true;
    }

    pub fn buffer_entries(&self) -> Vec<BufferInfo> {
        let mut entries = vec![BufferInfo {
            name: self.buffer.display_name(),
            modified: self.buffer.modified(),
            active: true,
        }];
        for document in &self.buffers {
            entries.push(BufferInfo {
                name: document.buffer.display_name(),
                modified: document.buffer.modified(),
                active: false,
            });
        }
        entries
    }

    fn switch_buffer_index(&mut self, index: usize) {
        if index == 0 || index > self.buffers.len() {
            return;
        }
        let document = self.buffers.remove(index - 1);
        let previous = self.stash_active();
        self.buffers.push(previous);
        self.show_document(document);
    }

    fn show_document(&mut self, document: OpenDocument) {
        self.image = None;
        self.image_reset = true;
        self.apply_document(document);
        if let Some(path) = self.buffer.path().map(PathBuf::from) {
            self.workspace.expand_to(&path);
        }
        self.focus = Focus::Editor;
        self.rebuild_outline();
        self.request_gutter();
        self.save_session();
        self.schedule_completion();
        self.dirty = true;
    }

    fn dirty_count(&self) -> usize {
        usize::from(self.buffer.modified())
            + self
                .buffers
                .iter()
                .filter(|document| document.buffer.modified())
                .count()
    }

    fn request_quit(&mut self) {
        self.pending_close = false;
        self.pending_quit = false;
        if self.dirty_count() == 0 {
            self.running = false;
            return;
        }
        let count = self.dirty_count();
        self.overlay = Some(Overlay::Dirty(DirtyState {
            action: DirtyAction::Quit,
            subject: format!(
                "{count} buffer{} unsaved.",
                if count == 1 { "" } else { "s" }
            ),
            detail: "Save before quitting?".to_string(),
            selected: 0,
        }));
        self.dirty = true;
    }

    fn save_all_for_quit(&mut self) {
        if self.buffer.modified() {
            if let Some(path) = self.buffer.path().map(PathBuf::from) {
                self.save_buffer_to(&path);
                if self.running {
                    self.save_all_for_quit();
                }
                return;
            }
            self.pending_quit = true;
            self.open_file_dialog(FileMode::SaveAs);
            return;
        }
        if let Some(index) = self
            .buffers
            .iter()
            .position(|document| document.buffer.modified())
        {
            self.switch_buffer_index(index + 1);
            self.save_all_for_quit();
            return;
        }
        self.running = false;
    }

    fn dirty_choice(&mut self, action: DirtyAction, choice: usize) {
        match action {
            DirtyAction::Close => match choice {
                0 => {
                    if let Some(path) = self.buffer.path().map(PathBuf::from) {
                        self.save_buffer_to(&path);
                        self.finish_close();
                    } else {
                        self.pending_close = true;
                        self.open_file_dialog(FileMode::SaveAs);
                    }
                }
                1 => self.finish_close(),
                _ => {
                    self.pending_close = false;
                }
            },
            DirtyAction::Quit => match choice {
                0 => self.save_all_for_quit(),
                1 => {
                    self.discard_all_recovery();
                    self.running = false;
                }
                _ => {
                    self.pending_quit = false;
                }
            },
        }
    }

    fn session_root(&self) -> PathBuf {
        self.project
            .as_ref()
            .map(|project| project.root.clone())
            .or_else(|| {
                (!self.workspace.root().as_os_str().is_empty())
                    .then(|| self.workspace.root().to_path_buf())
            })
            .or_else(|| {
                self.buffer
                    .path()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn recovery_dir(&self) -> PathBuf {
        recovery::session_dir(&self.session_root())
    }

    fn schedule_failure_safety(&mut self) {
        let now = Instant::now();
        let recovery = now + Duration::from_millis(750);
        if self.recovery_due.is_none_or(|due| recovery < due) {
            self.recovery_due = Some(recovery);
        }
        if self.config.editor.auto_save {
            let save = now + Duration::from_millis(self.config.editor.auto_save_ms);
            if self.auto_save_due.is_none_or(|due| save < due) {
                self.auto_save_due = Some(save);
            }
        }
    }

    fn tick_failure_safety(&mut self) {
        if self.recovery_due.is_some_and(|due| Instant::now() >= due) {
            self.recovery_due = None;
            self.snapshot_all();
        }
        if self.auto_save_due.is_some_and(|due| Instant::now() >= due) {
            self.auto_save_due = None;
            self.auto_save();
        }
    }

    fn snapshot_all(&mut self) {
        if !self.config.editor.recovery {
            return;
        }
        let directory = self.recovery_dir();
        let mut items = Vec::new();
        if self.buffer.modified() {
            let snapshot = self.snapshot_of_active();
            items.push((directory.clone(), snapshot));
        }
        for document in &self.buffers {
            if !document.buffer.modified() {
                continue;
            }
            let snapshot = snapshot_of(
                &document.buffer,
                document.cursor,
                document.scroll,
                document.anchor,
            );
            items.push((directory.clone(), snapshot));
        }
        for (directory, snapshot) in &items {
            let _ = recovery::write(directory, snapshot);
        }
        recovery::remember(items);
    }

    fn snapshot_of_active(&self) -> Snapshot {
        snapshot_of(&self.buffer, self.cursor, self.scroll, self.anchor)
    }

    fn auto_save(&mut self) {
        if !self.config.editor.auto_save
            || self.overlay.is_some()
            || self.prompt.is_some()
            || self.setup.is_some()
            || self.image.is_some()
        {
            return;
        }
        let directory = self.recovery_dir();
        let mut saved = false;
        if self.buffer.modified() && !self.recovered_ids.contains(&self.buffer.id()) {
            if let Some(path) = self.buffer.path().map(PathBuf::from) {
                if self.active_stamp == stamp(&path) {
                    self.backup_once(&path);
                    if self.buffer.save(&path).is_ok() {
                        self.buffer.set_modified(false);
                        self.history.mark_saved();
                        self.active_stamp = stamp(&path);
                        recovery::remove_path(&directory, &path);
                        saved = true;
                    }
                }
            }
        }
        for document in &mut self.buffers {
            if !document.buffer.modified() || self.recovered_ids.contains(&document.buffer.id()) {
                continue;
            }
            let Some(path) = document.buffer.path().map(PathBuf::from) else {
                continue;
            };
            if document.stamp != stamp(&path) {
                continue;
            }
            if self.backed_up.insert(path.clone()) {
                let _ = save::backup(&path);
            }
            if document.buffer.save(&path).is_ok() {
                document.buffer.set_modified(false);
                document.history.mark_saved();
                document.stamp = stamp(&path);
                recovery::remove_path(&directory, &path);
                saved = true;
            }
        }
        if saved {
            self.set_message("Autosaved");
            self.dirty = true;
        }
    }

    fn backup_once(&mut self, path: &Path) {
        if self.backed_up.insert(path.to_path_buf()) {
            let _ = save::backup(path);
        }
    }

    fn remove_snapshot_for(&self, name: &str, path: Option<&Path>) {
        let directory = self.recovery_dir();
        if let Some(path) = path {
            recovery::remove_path(&directory, path);
        } else {
            let snapshot =
                Snapshot::current(None, name.to_string(), String::new(), (0, 0), 0, None, true);
            recovery::remove(&directory, &snapshot);
        }
    }

    fn remove_snapshot_active(&self) {
        self.remove_snapshot_for(&self.buffer.display_name(), self.buffer.path());
    }

    fn discard_all_recovery(&self) {
        recovery::remove_all(&self.recovery_dir());
    }

    fn check_recovery(&mut self) {
        if self.recovery_checked {
            return;
        }
        self.recovery_checked = true;
        recovery::cleanup(7 * 24 * 60 * 60);
        if !self.config.editor.recovery {
            return;
        }
        let directory = self.recovery_dir();
        let mut entries = Vec::new();
        for snapshot in recovery::list(&directory) {
            if !snapshot.modified {
                recovery::remove(&directory, &snapshot);
                continue;
            }
            let stale = snapshot.path.as_ref().is_some_and(|path| {
                std::fs::read(path).is_ok_and(|bytes| save::hash_bytes(&bytes) == snapshot.hash)
            });
            if stale {
                recovery::remove(&directory, &snapshot);
            } else {
                entries.push(snapshot);
            }
        }
        if !entries.is_empty() {
            self.setup = None;
            self.overlay = Some(Overlay::Recovery(RecoveryState {
                entries,
                selected: 0,
            }));
            self.dirty = true;
        }
    }

    fn recover_snapshot(&mut self, snapshot: &Snapshot) {
        let mut buffer = Buffer::from_text(&snapshot.text);
        buffer.set_modified(true);
        buffer.set_path(snapshot.path.clone());
        if snapshot.path.is_none() {
            buffer.set_name(Some(snapshot.name.clone()));
        }
        let active_empty = self.buffer.path().is_none()
            && self.buffer.text().is_empty()
            && !self.buffer.modified();
        if !active_empty {
            let previous = self.stash_active();
            self.buffers.push(previous);
        }
        self.buffer = buffer;
        self.cursor = Cursor {
            line: snapshot.cursor_line,
            col: snapshot.cursor_col,
        };
        self.scroll = snapshot.scroll;
        self.anchor = match (snapshot.anchor_line, snapshot.anchor_col) {
            (Some(line), Some(col)) => Some(Cursor { line, col }),
            _ => None,
        };
        self.goal = None;
        self.history = History::new();
        self.active_stamp = snapshot.path.as_deref().and_then(stamp);
        self.recovered_ids.insert(self.buffer.id());
        self.rebuild_wrap();
        self.ensure_visible();
        self.prepare();
        self.dirty = true;
    }

    fn recover_all(&mut self, entries: &[Snapshot]) {
        for snapshot in entries {
            self.recover_snapshot(snapshot);
        }
        self.set_message("Recovered unsaved work");
    }

    fn open_file_dialog(&mut self, mode: FileMode) {
        if mode == FileMode::SaveAs && self.image.is_some() {
            self.set_message("Open a text file to save");
            return;
        }
        let current = self.buffer.path().map(PathBuf::from);
        let directory = fileops::directory_for(current.as_deref(), self.workspace.root());
        let input = match mode {
            FileMode::Open | FileMode::Rename => String::new(),
            FileMode::SaveAs => fileops::default_name(current.as_deref()),
            FileMode::NewFile => "untitled.tex".to_string(),
            FileMode::NewFolder => "untitled".to_string(),
        };
        self.open_file_dialog_at(mode, directory, input, current);
    }

    fn open_file_dialog_at(
        &mut self,
        mode: FileMode,
        directory: PathBuf,
        input: String,
        source: Option<PathBuf>,
    ) {
        self.completion = None;
        let mut dialog = FileDialogState::new(mode, directory, input);
        dialog.source = source;
        if matches!(
            mode,
            FileMode::NewFile | FileMode::NewFolder | FileMode::Rename
        ) {
            let root = self.workspace.root();
            if !root.as_os_str().is_empty() {
                dialog.boundary = Some(root.to_path_buf());
            }
        }
        self.overlay = Some(Overlay::FileDialog(dialog));
        self.dirty = true;
    }

    fn create_file(&mut self, path: &Path) {
        if path.exists() {
            self.set_message(format!("{} already exists", path.display()));
            return;
        }
        match std::fs::write(path, b"") {
            Ok(()) => {
                self.workspace.refresh();
                self.workspace.expand_to(path);
                self.open_document(path, None);
                self.rebuild_outline();
                self.set_message(format!("Created {}", path.display()));
            }
            Err(error) => self.set_message(format!("Cannot create {}: {error}", path.display())),
        }
    }

    fn create_folder(&mut self, path: &Path) {
        if path.exists() {
            self.set_message(format!("{} already exists", path.display()));
            return;
        }
        match std::fs::create_dir(path) {
            Ok(()) => {
                self.workspace.refresh();
                self.workspace.expand_to(path);
                self.set_message(format!("Created {}", path.display()));
            }
            Err(error) => self.set_message(format!("Cannot create {}: {error}", path.display())),
        }
    }

    fn duplicate_path(&mut self, path: &Path) {
        let target = fileops::unique_path(path);
        match std::fs::copy(path, &target) {
            Ok(_) => {
                self.workspace.refresh();
                self.workspace.expand_to(&target);
                self.set_message(format!("Copied to {}", target.display()));
            }
            Err(error) => self.set_message(format!("Cannot copy: {error}")),
        }
    }

    fn rename_root(&self) -> PathBuf {
        self.project.as_ref().map_or_else(
            || self.workspace.root().to_path_buf(),
            |project| project.root.clone(),
        )
    }

    fn request_rename(&mut self, from: &Path, to: &Path) {
        if from == to {
            return;
        }
        if to.exists() {
            self.set_message(format!("{} already exists", to.display()));
            return;
        }
        let root = self.rename_root();
        let plan = if root.as_os_str().is_empty() {
            Vec::new()
        } else {
            crate::project::refs::plan(&root, from, to)
        };
        if let Some(name) = self.rename_conflict(&plan) {
            self.set_message(format!("Save {name} before renaming"));
            return;
        }
        if plan.is_empty() {
            self.rename_path(from, to, &plan);
            return;
        }
        let count = plan.len();
        let mut detail = format!(
            "Update references in {count} file{}.",
            if count == 1 { "" } else { "s" }
        );
        if from.starts_with(&root) && self.is_entrypoint(from) {
            detail.push_str(" This file is a project entrypoint; edit mutproject.toml if needed.");
        }
        self.overlay = Some(Overlay::Confirm(ConfirmState {
            subject: format!("Rename {}?", from.display()),
            detail,
            action: ConfirmAction::Rename {
                from: from.to_path_buf(),
                to: to.to_path_buf(),
            },
            return_to: None,
        }));
        self.dirty = true;
    }

    fn confirm_rename(&mut self, from: &Path, to: &Path) {
        let root = self.rename_root();
        let plan = if root.as_os_str().is_empty() {
            Vec::new()
        } else {
            crate::project::refs::plan(&root, from, to)
        };
        if let Some(name) = self.rename_conflict(&plan) {
            self.set_message(format!("Save {name} before renaming"));
            return;
        }
        self.rename_path(from, to, &plan);
    }

    fn rename_conflict(&self, plan: &[crate::project::refs::Rewritten]) -> Option<String> {
        let open = |path: &Path, buffer: &Buffer| {
            (buffer.modified() && path == buffer.path().unwrap_or(Path::new("")))
                .then(|| buffer.display_name())
        };
        for rewritten in plan {
            if let Some(name) = open(&rewritten.path, &self.buffer) {
                return Some(name);
            }
            for document in &self.buffers {
                if let Some(name) = open(&rewritten.path, &document.buffer) {
                    return Some(name);
                }
            }
        }
        None
    }

    fn is_entrypoint(&self, path: &Path) -> bool {
        self.project
            .as_ref()
            .is_some_and(|project| project.has_entrypoint(path))
    }

    fn rename_path(&mut self, from: &Path, to: &Path, plan: &[crate::project::refs::Rewritten]) {
        if from == to {
            return;
        }
        if to.exists() {
            self.set_message(format!("{} already exists", to.display()));
            return;
        }
        if let Err(error) = std::fs::rename(from, to) {
            self.set_message(format!("Cannot rename: {error}"));
            return;
        }
        if let Some(path) = self.buffer.path().map(PathBuf::from) {
            if let Some(new) = repath(&path, from, to) {
                self.buffer.set_path(Some(new.clone()));
                self.active_stamp = stamp(&new);
            }
        }
        for document in &mut self.buffers {
            if let Some(path) = document.buffer.path().map(PathBuf::from) {
                if let Some(new) = repath(&path, from, to) {
                    document.buffer.set_path(Some(new.clone()));
                    document.stamp = stamp(&new);
                }
            }
        }
        let mut failed = 0usize;
        for rewritten in plan {
            let target =
                repath(&rewritten.path, from, to).unwrap_or_else(|| rewritten.path.clone());
            match save::atomic_write(&target, rewritten.after.as_bytes()) {
                Ok(()) => self.reload_rewritten(&target),
                Err(_) => failed += 1,
            }
        }
        recovery::remove_tree(&self.recovery_dir(), from);
        save::remove_backups(from);
        self.workspace.refresh();
        self.workspace.expand_to(to);
        self.rebuild_outline();
        self.save_session();
        self.request_git_status();
        self.request_gutter();
        self.schedule_failure_safety();
        if failed > 0 {
            self.set_message(format!(
                "Renamed, but {failed} reference file{} could not be updated",
                if failed == 1 { "" } else { "s" }
            ));
        } else {
            self.set_message(format!("Renamed to {}", to.display()));
        }
    }

    fn reload_rewritten(&mut self, path: &Path) {
        if self.buffer.path() == Some(path) && !self.buffer.modified() {
            if let Ok(buffer) = Buffer::load(path) {
                self.buffer = buffer;
                self.history = History::new();
                clamp_cursor(&self.buffer, &mut self.cursor);
                self.active_stamp = stamp(path);
                self.rebuild_wrap();
                self.ensure_visible();
            }
            return;
        }
        for document in &mut self.buffers {
            if document.buffer.path() == Some(path) && !document.buffer.modified() {
                if let Ok(buffer) = Buffer::load(path) {
                    document.buffer = buffer;
                    document.history = History::new();
                    clamp_cursor(&document.buffer, &mut document.cursor);
                    document.stamp = stamp(path);
                }
                return;
            }
        }
    }
    fn delete_path(&mut self, path: &Path) {
        let result = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        if let Err(error) = result {
            self.set_message(format!("Cannot delete {}: {error}", path.display()));
            return;
        }
        while self
            .buffer
            .path()
            .is_some_and(|active| active.starts_with(path))
        {
            self.finish_close();
        }
        self.buffers.retain(|document| {
            !document
                .buffer
                .path()
                .is_some_and(|file| file.starts_with(path))
        });
        recovery::remove_tree(&self.recovery_dir(), path);
        save::remove_backups(path);
        self.workspace.refresh();
        self.rebuild_outline();
        self.save_session();
        self.request_git_status();
        self.request_gutter();
        self.set_message(format!("Deleted {}", path.display()));
    }

    /// Write the active buffer to `path` and adopt it as the buffer's file.
    fn save_buffer_to(&mut self, path: &Path) {
        let old_path = self.buffer.path().map(PathBuf::from);
        let old_name = self.buffer.display_name();
        if path.is_dir() {
            self.set_message(format!("{} is a directory", path.display()));
            return;
        }
        if let Some(parent) = path.parent() {
            if !parent.is_dir() {
                self.set_message(format!("{} does not exist", parent.display()));
                return;
            }
        }
        self.backup_once(path);
        if let Err(error) = self.buffer.save(path) {
            self.set_message(format!("Cannot save {}: {error}", path.display()));
            return;
        }
        self.buffer.set_path(Some(path.to_path_buf()));
        self.buffer.set_modified(false);
        self.history.mark_saved();
        self.active_stamp = stamp(path);
        self.workspace.refresh();
        self.workspace.expand_to(path);
        self.rebuild_outline();
        self.project_due = Some(Instant::now() + Duration::from_millis(250));
        self.schedule_completion();
        self.save_session();
        self.request_git_status();
        self.request_gutter();
        if path.extension().is_some_and(|extension| extension == "tex") {
            self.schedule_build();
        }
        self.remove_snapshot_for(&old_name, old_path.as_deref());
        self.remove_snapshot_for(&self.buffer.display_name(), Some(path));
        self.recovered_ids.remove(&self.buffer.id());
        self.set_message(format!("Saved {}", path.display()));
        self.dirty = true;
        self.close_active_for_save();
    }

    fn save(&mut self) {
        if let Some(path) = self.buffer.path().map(PathBuf::from) {
            self.save_buffer_to(&path);
        } else {
            self.open_file_dialog(FileMode::SaveAs);
        }
    }

    fn reload_active(&mut self) {
        let Some(path) = self.buffer.path().map(PathBuf::from) else {
            self.set_message("No file to reload");
            return;
        };
        match Buffer::load(&path) {
            Ok(buffer) => {
                self.buffer = buffer;
                self.history = History::new();
                clamp_cursor(&self.buffer, &mut self.cursor);
                self.anchor = None;
                self.active_stamp = stamp(&path);
                self.rebuild_wrap();
                self.ensure_visible();
                self.prepare();
                self.schedule_build();
                self.set_message(format!("Reloaded {}", self.buffer.display_name()));
                self.dirty = true;
            }
            Err(error) => self.set_message(format!("Cannot reload: {error}")),
        }
    }

    fn undo(&mut self) {
        match self.history.undo(&mut self.buffer) {
            Some(cursor) => {
                self.cursor = cursor;
                self.anchor = None;
                self.buffer.set_modified(self.history.is_modified());
                self.rebuild_wrap();
                self.ensure_visible();
                self.schedule_build();
                self.schedule_failure_safety();
                self.completion_dismissed = None;
                self.refresh_completion();
                self.set_message("Undo");
            }
            None => self.set_message("Nothing to undo"),
        }
        self.dirty = true;
    }

    fn redo(&mut self) {
        match self.history.redo(&mut self.buffer) {
            Some(cursor) => {
                self.cursor = cursor;
                self.anchor = None;
                self.buffer.set_modified(self.history.is_modified());
                self.rebuild_wrap();
                self.ensure_visible();
                self.schedule_build();
                self.schedule_failure_safety();
                self.completion_dismissed = None;
                self.refresh_completion();
                self.set_message("Redo");
            }
            None => self.set_message("Nothing to redo"),
        }
        self.dirty = true;
    }

    fn move_left(&mut self, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.cursor.move_left(&self.buffer);
        self.goal = None;
        self.ensure_visible();
    }

    fn move_right(&mut self, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.cursor.move_right(&self.buffer);
        self.goal = None;
        self.ensure_visible();
    }

    fn move_home(&mut self, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.cursor.move_home();
        self.goal = None;
        self.ensure_visible();
    }

    fn move_end(&mut self, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.cursor.move_end(&self.buffer);
        self.goal = None;
        self.ensure_visible();
    }

    fn move_to_start(&mut self, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.cursor.move_to_start();
        self.goal = None;
        self.ensure_visible();
    }

    fn move_to_end(&mut self, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.cursor.move_to_end(&self.buffer);
        self.goal = None;
        self.ensure_visible();
    }

    fn move_rows(&mut self, rows: usize, up: bool, select: bool) {
        if select {
            self.begin_selection();
        } else {
            self.clear_selection();
        }
        self.ensure_wrap();
        let (row, visual) = self.wrap.cursor_at(&self.buffer, self.cursor);
        let goal = self.goal.unwrap_or(visual);
        let last = self.wrap.total_rows().saturating_sub(1);
        let target = if up {
            row.saturating_sub(rows)
        } else {
            row.saturating_add(rows).min(last)
        };
        let (line, col) = self.wrap.pos_at(&self.buffer, target, goal);
        self.cursor.line = line;
        self.cursor.col = col;
        self.goal = Some(goal);
        self.ensure_visible();
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn inspector_width(&self) -> u16 {
        if !self.inspector.open {
            return 0;
        }
        let width = u32::from(self.width.max(1));
        let tab_min = u32::from(crate::ui::inspector::minimum_tab_width(self));
        let editor_title = format!(" μT {} ", env!("CARGO_PKG_VERSION"));
        let editor_min = u32::try_from(editor_title.chars().count() + 2).unwrap_or(10);
        let min = (width / 8).max(tab_min).max(1).min(width);
        let max = (width * 7 / 8)
            .min(width.saturating_sub(editor_min))
            .max(min)
            .min(width);
        let desired = (f32::from(self.width.max(1)) * self.inspector.split).round() as u32;
        u16::try_from(desired.clamp(min, max)).unwrap_or(u16::MAX)
    }

    /// Shift+Left widens the inspector, Shift+Right narrows it. The split
    /// stays inside one eighth and seven eighths of the window.
    fn resize_inspector(&mut self, wider: bool) {
        let step = 4.0 / f32::from(self.width.max(1));
        let split = if wider {
            self.inspector.split + step
        } else {
            self.inspector.split - step
        };
        self.inspector.split = split.clamp(0.125, 0.875);
        // Pull the page off the screen and raster again only after the split
        // has been still for half a second. The upload stays cached, so a
        // resize never retransmits the image.
        self.preview_hidden = true;
        if let Some(image) = &mut self.image {
            image.placement = None;
        }
        self.preview_due = Some(Instant::now() + Duration::from_millis(500));
        self.rebuild_wrap();
        self.ensure_visible();
        self.dirty = true;
    }

    pub fn text_width(&self) -> usize {
        let editor_width = self.width.saturating_sub(self.inspector_width());
        let inner = editor_width.saturating_sub(2);
        usize::from(inner.saturating_sub(self.gutter_width())).max(1)
    }

    pub fn editor_rows(&self) -> usize {
        // One status row and two border rows.
        usize::from(self.height.saturating_sub(3)).max(1)
    }

    pub fn gutter_width(&self) -> u16 {
        let digits = self.buffer.line_count().max(1).to_string().len();
        u16::try_from(digits + 2).unwrap_or(u16::MAX)
    }

    pub fn rebuild_wrap(&mut self) {
        self.wrap = WrapMap::build(
            &self.buffer,
            self.text_width(),
            self.config.editor.tab_width,
        );
    }

    fn ensure_wrap(&mut self) {
        let width = self.text_width();
        if self.wrap.width() != width
            || self.wrap.buffer_id() != self.buffer.id()
            || self.wrap.version() != self.buffer.version()
        {
            self.rebuild_wrap();
        }
    }

    pub fn ensure_visible(&mut self) {
        self.ensure_wrap();
        let (row, _) = self.wrap.cursor_at(&self.buffer, self.cursor);
        let rows = self.editor_rows();
        let margin = self.config.editor.scrolloff.min(rows.saturating_sub(1) / 2);

        if row < self.scroll + margin {
            self.scroll = row.saturating_sub(margin);
        } else if row + margin >= self.scroll + rows {
            self.scroll = row + margin + 1 - rows;
        }

        let max_scroll = self.wrap.total_rows().saturating_sub(rows);
        self.scroll = self.scroll.min(max_scroll);
    }

    pub fn cursor_row_col(&self) -> (usize, usize) {
        self.wrap.cursor_at(&self.buffer, self.cursor)
    }

    pub fn position_percent(&self) -> u16 {
        let total = self.wrap.total_rows();
        if total <= 1 {
            return 100;
        }
        let (row, _) = self.cursor_row_col();
        u16::try_from(row * 100 / (total - 1)).unwrap_or(100)
    }

    pub fn set_message(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), Instant::now() + MESSAGE_TIME));
    }

    pub fn message(&self) -> Option<&str> {
        match &self.message {
            Some((text, until)) if *until > Instant::now() => Some(text),
            _ => None,
        }
    }
}

fn spawn_build_worker() -> (Sender<BuildRequest>, Receiver<BuildReport>) {
    let (request_tx, request_rx) = mpsc::channel::<BuildRequest>();
    let (report_tx, report_rx) = mpsc::channel::<BuildReport>();
    std::thread::Builder::new()
        .name("mut-build".to_string())
        .spawn(move || {
            let mut backend: Box<dyn TexBackend> = backend();
            while let Ok(request) = request_rx.recv() {
                let report = backend.build(&request);
                if report_tx.send(report).is_err() {
                    break;
                }
            }
        })
        .ok();
    (request_tx, report_rx)
}

fn rasterize(
    request: &RasterRequest,
    proxies: &mut Vec<(u64, usize, u32, bool, pdf::RenderedPage)>,
    full: &mut Option<(u64, usize, u32, bool, pdf::RenderedPage)>,
) -> Result<pdf::RenderedPage, String> {
    let rendered = match request.scale {
        RasterScale::Width(width) => {
            if !request.prefetch {
                // Keep the window of warm pages tight, as a ring buffer
                // would, and drop proxies from an older pane width.
                proxies.retain(|entry| {
                    entry.2 == width
                        && entry.3 == request.night
                        && entry.1.abs_diff(request.page) <= PREFETCH_PAGES
                });
            }
            if let Some((_, _, _, _, page)) = proxies.iter().find(|entry| {
                entry.1 == request.page && entry.2 == width && entry.3 == request.night
            }) {
                Ok(page.clone())
            } else {
                let rendered = pdf::render_page_at_width(
                    request.pdf.clone(),
                    request.page,
                    width,
                    request.night,
                );
                if let Ok(ref page) = rendered {
                    proxies.insert(
                        0,
                        (
                            request.hash,
                            request.page,
                            width,
                            request.night,
                            page.clone(),
                        ),
                    );
                    proxies.truncate(16);
                }
                rendered
            }
        }
        RasterScale::Crop(width) => {
            if let Some((_, _, _, _, page)) = full.as_ref().filter(|entry| {
                entry.0 == request.hash
                    && entry.1 == request.page
                    && entry.2 == width
                    && entry.3 == request.night
            }) {
                Ok(page.clone())
            } else {
                let rendered = pdf::render_page_at_width(
                    request.pdf.clone(),
                    request.page,
                    width,
                    request.night,
                );
                if let Ok(ref page) = rendered {
                    *full = Some((
                        request.hash,
                        request.page,
                        width,
                        request.night,
                        page.clone(),
                    ));
                }
                rendered
            }
        }
    };
    rendered
}

fn spawn_raster_worker() -> (
    Sender<RasterRequest>,
    Sender<RasterRequest>,
    Receiver<RasterResult>,
) {
    let (raster_tx, raster_request_rx) = mpsc::channel::<RasterRequest>();
    let (prefetch_tx, prefetch_request_rx) = mpsc::channel::<RasterRequest>();
    let (raster_result_tx, raster_rx) = mpsc::channel::<RasterResult>();
    // Display-sized pages: (hash, page, width, night, image).
    let mut proxies: Vec<(u64, usize, u32, bool, pdf::RenderedPage)> = Vec::new();
    // The one zoomed page a crop needs, at its display width.
    let mut full: Option<(u64, usize, u32, bool, pdf::RenderedPage)> = None;
    let mut focus: Option<(u64, usize)> = None;
    std::thread::Builder::new()
        .name("mut-raster".to_string())
        .spawn(move || loop {
            // A page the user is looking at always goes before a neighbour.
            let request = match raster_request_rx.recv_timeout(Duration::from_millis(25)) {
                Ok(request) => request,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    match prefetch_request_rx.try_recv() {
                        Ok(request) => request,
                        Err(_) => continue,
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };

            if !request.prefetch {
                focus = Some((request.hash, request.page));
            } else if focus.is_some_and(|(hash, page)| {
                hash != request.hash || page.abs_diff(request.page) > PREFETCH_PAGES
            }) {
                // A page turn made this neighbour stale.
                continue;
            }
            if proxies.first().is_some_and(|entry| entry.0 != request.hash) {
                proxies.clear();
            }
            if full.as_ref().is_some_and(|entry| entry.0 != request.hash) {
                full = None;
            }

            let started = Instant::now();
            let rendered = rasterize(&request, &mut proxies, &mut full);
            tracing::debug!(
                page = request.page,
                scale = ?request.scale,
                prefetch = request.prefetch,
                ms = started.elapsed().as_millis(),
                ok = rendered.is_ok(),
                "raster"
            );
            let result = RasterResult {
                id: request.id,
                hash: request.hash,
                page: request.page,
                scale: request.scale,
                night: request.night,
                prefetch: request.prefetch,
                rendered,
            };
            if raster_result_tx.send(result).is_err() {
                break;
            }
        })
        .ok();
    (raster_tx, prefetch_tx, raster_rx)
}

fn spawn_git_worker() -> (Sender<GitRequest>, Receiver<GitReply>) {
    let (request_tx, request_rx) = mpsc::channel::<GitRequest>();
    let (reply_tx, reply_rx) = mpsc::channel::<GitReply>();
    std::thread::Builder::new()
        .name("mut-git".to_string())
        .spawn(move || {
            while let Ok(request) = request_rx.recv() {
                let reply = match request {
                    GitRequest::Status(root) => {
                        GitReply::Status(git::Repo::discover(&root).and_then(|repo| repo.status()))
                    }
                    GitRequest::Gutter { root, path } => {
                        let result = git::Repo::discover(&root).and_then(|repo| repo.gutter(&path));
                        GitReply::Gutter(path, result)
                    }
                    GitRequest::Diff {
                        root,
                        path,
                        untracked,
                    } => {
                        let result = git::Repo::discover(&root).and_then(|repo| {
                            if untracked {
                                repo.diff_untracked(&path)
                            } else {
                                repo.diff(&path)
                            }
                        });
                        GitReply::Text(
                            format!("Diff {}", path.display()),
                            result.map(|text| text.lines().map(str::to_string).collect()),
                        )
                    }
                    GitRequest::Log { root, path } => {
                        let title = path.as_ref().map_or_else(
                            || "Log (repository)".to_string(),
                            |path| format!("Log {}", path.display()),
                        );
                        GitReply::Text(
                            title,
                            git::Repo::discover(&root)
                                .and_then(|repo| repo.log(path.as_deref(), 100)),
                        )
                    }
                    GitRequest::Blame { root, path } => GitReply::Text(
                        format!("Blame {}", path.display()),
                        git::Repo::discover(&root).and_then(|repo| repo.blame(&path)),
                    ),
                    GitRequest::Stage { root, path } => GitReply::Done(
                        git::Repo::discover(&root)
                            .and_then(|repo| repo.stage(&[path]))
                            .map(|()| "Staged".to_string()),
                    ),
                    GitRequest::StageAll(root) => GitReply::Done(
                        git::Repo::discover(&root)
                            .and_then(|repo| repo.stage_all())
                            .map(|()| "Staged all".to_string()),
                    ),
                    GitRequest::Unstage { root, path } => GitReply::Done(
                        git::Repo::discover(&root)
                            .and_then(|repo| repo.unstage(&[path]))
                            .map(|()| "Unstaged".to_string()),
                    ),
                    GitRequest::Commit { root, message } => {
                        GitReply::Done(git::Repo::discover(&root).and_then(|repo| {
                            repo.stage_all()?;
                            repo.commit(&message)
                        }))
                    }
                };
                if reply_tx.send(reply).is_err() {
                    break;
                }
            }
        })
        .ok();
    (request_tx, reply_rx)
}

fn backend() -> Box<dyn TexBackend> {
    Box::new(crate::tex::embedded::PhitexBackend::new())
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn stamp(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// The nearest ancestor directory containing `mutproject.toml`. A file starts
/// from its parent; a directory starts from itself.
fn project_root_for(path: &std::path::Path) -> Option<PathBuf> {
    let mut current = Some(if path.is_dir() { path } else { path.parent()? });
    for _ in 0..12 {
        let directory = current?;
        if directory
            .join(crate::project::manifest::FILE_NAME)
            .is_file()
        {
            return Some(directory.to_path_buf());
        }
        current = directory.parent();
    }
    None
}

/// Where a session belongs: the project root, the directory itself, or the
/// parent of a file.
fn session_key(target: &std::path::Path) -> PathBuf {
    project_root_for(target)
        .or_else(|| target.is_dir().then(|| target.to_path_buf()))
        .or_else(|| target.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn repath(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    path.strip_prefix(from).ok().map(|rest| to.join(rest))
}

fn snapshot_of(buffer: &Buffer, cursor: Cursor, scroll: usize, anchor: Option<Cursor>) -> Snapshot {
    Snapshot::current(
        buffer.path(),
        buffer.display_name(),
        buffer.text(),
        (cursor.line, cursor.col),
        scroll,
        anchor.map(|anchor| (anchor.line, anchor.col)),
        buffer.modified(),
    )
}

/// Project issues enter Problems as ordinary entries, carrying their file.
/// Git availability is a warning in the editor: it never blocks the work.
fn issue_to_problem(issue: &crate::project::Issue) -> Problem {
    let severity = if matches!(issue.rule, "root.git" | "root.repo") {
        Severity::Warning
    } else {
        issue.severity
    };
    Problem {
        line: issue.line.unwrap_or(1).saturating_sub(1),
        severity,
        message: format!("{}: {}", issue.rule, issue.message),
        path: issue.path.clone(),
    }
}

const IMAGE_EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"];

fn decode_image(bytes: &[u8]) -> Result<(Vec<ImageFrame>, u32, u32), String> {
    const MAX_PIXELS: u64 = 40_000_000;
    let format = image::guess_format(bytes).map_err(|error| error.to_string())?;
    if format == image::ImageFormat::Gif {
        use image::codecs::gif::GifDecoder;
        use image::AnimationDecoder as _;

        let decoder =
            GifDecoder::new(std::io::Cursor::new(bytes)).map_err(|error| error.to_string())?;
        let collected = decoder
            .into_frames()
            .collect_frames()
            .map_err(|error| error.to_string())?;
        let mut frames = Vec::new();
        let mut dimensions = (0, 0);
        for frame in collected.into_iter().take(240) {
            let (numerator, denominator) = frame.delay().numer_denom_ms();
            let milliseconds = numerator.checked_div(denominator).unwrap_or(100);
            let buffer = frame.into_buffer();
            if dimensions == (0, 0) {
                dimensions = buffer.dimensions();
            }
            frames.push(ImageFrame {
                rgba: Arc::new(buffer.into_raw()),
                delay: Duration::from_millis(u64::from(milliseconds.max(20))),
            });
        }
        if frames.is_empty() {
            return Err("the GIF has no frames".to_string());
        }
        let total = u64::from(dimensions.0) * u64::from(dimensions.1) * 4 * frames.len() as u64;
        if total > 256 * 1024 * 1024 {
            frames.truncate(1);
        }
        return Ok((frames, dimensions.0, dimensions.1));
    }

    let decoded = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    let decoded = if u64::from(decoded.width()) * u64::from(decoded.height()) > MAX_PIXELS {
        decoded.resize(4096, 4096, image::imageops::FilterType::Triangle)
    } else {
        decoded
    };
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok((
        vec![ImageFrame {
            rgba: Arc::new(rgba.into_raw()),
            delay: Duration::ZERO,
        }],
        width,
        height,
    ))
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn image_geometry(image: &ImageView, rect: ratatui::layout::Rect) -> Option<ImagePlacement> {
    let (cell_width, cell_height) = crate::term::cell_size();
    let cell_width = f32::from(cell_width.max(1));
    let cell_height = f32::from(cell_height.max(1));
    let max_columns = f32::from(rect.width);
    let max_rows = f32::from(rect.height);
    let scale = ((max_columns * cell_width) / image.width as f32)
        .min((max_rows * cell_height) / image.height as f32);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let columns = ((image.width as f32 * scale) / cell_width)
        .round()
        .clamp(1.0, max_columns) as u16;
    let rows = ((image.height as f32 * scale) / cell_height)
        .round()
        .clamp(1.0, max_rows) as u16;
    Some(ImagePlacement {
        cells: (columns, rows),
        at: (
            rect.x + rect.width.saturating_sub(columns) / 2,
            rect.y + rect.height.saturating_sub(rows) / 2,
        ),
    })
}

fn clamp_cursor(buffer: &Buffer, cursor: &mut Cursor) {
    cursor.line = cursor.line.min(buffer.line_count().saturating_sub(1));
    let width = buffer.line_str(cursor.line).chars().count();
    cursor.col = cursor.col.min(width);
}

fn same_path(left: &std::path::Path, right: &std::path::Path) -> bool {
    left == right
        || match (left.canonicalize(), right.canonicalize()) {
            (Ok(left), Ok(right)) => left == right,
            _ => left.ends_with(right) || right.ends_with(left),
        }
}

fn is_global(id: &str) -> bool {
    matches!(
        id,
        commands::QUIT
            | commands::REDRAW
            | commands::SAVE
            | commands::PALETTE
            | commands::HELP
            | commands::BUILD
            | commands::TOGGLE_INSPECTOR
            | commands::FOCUS_EDITOR
            | commands::FOCUS_INSPECTOR
            | commands::INSPECTOR_PROBLEMS
            | commands::INSPECTOR_LOG
            | commands::INSPECTOR_PREVIEW
            | commands::INSPECTOR_FILES
            | commands::INSPECTOR_OUTLINE
            | commands::INSPECTOR_GIT
            | commands::LICENSE
            | commands::RESET_KEYS
    )
}

fn fuzzy(haystack: &str, needle: &str) -> bool {
    let mut chars = haystack.chars();
    needle
        .chars()
        .all(|wanted| chars.by_ref().any(|ch| ch == wanted))
}

fn system_copy(text: &str) {
    use std::io::Write as _;
    let backends: [(&str, &[&str]); 3] =
        [("wl-copy", &[]), ("xclip", &["-sel", "c"]), ("pbcopy", &[])];
    for (program, args) in backends {
        let Ok(mut child) = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        return;
    }
}

fn system_paste() -> Option<String> {
    let backends: [(&str, &[&str]); 3] = [
        ("wl-paste", &[]),
        ("xclip", &["-sel", "c", "-o"]),
        ("pbcopy", &[]),
    ];
    for (program, args) in backends {
        let Ok(output) = Command::new(program)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        if let Ok(text) = String::from_utf8(output.stdout) {
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::with_size(None, 100, 30)
    }

    fn paper() -> App {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        App::with_size(Some(path), 100, 30)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(ch: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL)
    }

    #[test]
    fn ctrl_q_stops_the_app() {
        let mut app = app();
        app.handle_key(ctrl('q'));
        assert!(!app.running);
    }

    #[test]
    fn unbound_keys_leave_the_app_running() {
        let mut app = app();
        app.handle_key(key(KeyCode::Char('x')));
        assert!(app.running);
    }

    #[test]
    fn redraw_marks_the_frame_dirty() {
        let mut app = app();
        app.dirty = false;
        app.handle_key(ctrl('l'));
        assert!(app.dirty);
    }

    #[test]
    fn opens_a_file_and_puts_the_cursor_at_the_top() {
        let app = paper();
        assert_eq!(app.cursor, Cursor::new());
        assert!(app.buffer.line_count() > 10);
        assert_eq!(app.buffer.display_name(), "paper.tex");
    }

    #[test]
    fn layout_reserves_the_frame_and_status() {
        let app = App::with_size(None, 80, 24);
        assert_eq!(app.text_width(), 80 - 2 - usize::from(app.gutter_width()));
        assert_eq!(app.editor_rows(), 21);
    }

    #[test]
    fn down_moves_a_visual_row_and_keeps_the_goal_column() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta\nab\ngamma delta");
        app.rebuild_wrap();
        app.cursor.col = 10;
        app.handle_key(key(KeyCode::Down));
        assert_eq!(app.cursor.line, 1);
        assert_eq!(app.cursor.col, 2);
        app.handle_key(key(KeyCode::Down));
        assert_eq!(app.cursor.line, 2);
        assert_eq!(app.cursor.col, 10);
    }

    #[test]
    fn movement_stays_inside_the_buffer() {
        let mut app = app();
        app.buffer = Buffer::from_text("one");
        app.rebuild_wrap();
        for _ in 0..10 {
            app.handle_key(key(KeyCode::Down));
            app.handle_key(key(KeyCode::Right));
        }
        assert_eq!(app.cursor.line, 0);
        assert_eq!(app.cursor.col, 3);
    }

    #[test]
    fn arabic_columns_survive_horizontal_movement() {
        let mut app = app();
        app.buffer = Buffer::from_text("سلام");
        app.rebuild_wrap();
        app.handle_key(key(KeyCode::Right));
        assert_eq!(app.cursor.col, 1);
        app.handle_key(key(KeyCode::End));
        assert_eq!(app.cursor.col, 4);
    }

    #[test]
    fn missing_files_report_a_message() {
        let app = App::with_size(Some(PathBuf::from("/nonexistent/mut.tex")), 80, 24);
        assert!(app.message().is_some());
    }

    #[test]
    fn typing_inserts_and_moves_the_cursor() {
        let mut app = app();
        for ch in "hello".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        assert_eq!(app.buffer.text(), "hello");
        assert_eq!(app.cursor.col, 5);
    }

    #[test]
    fn backspace_removes_a_whole_arabic_letter() {
        let mut app = app();
        app.buffer = Buffer::from_text("سلام");
        app.cursor = Cursor { line: 0, col: 4 };
        app.rebuild_wrap();
        app.handle_key(key(KeyCode::Backspace));
        assert_eq!(app.buffer.text(), "سلا");
        assert_eq!(app.cursor.col, 3);
    }

    #[test]
    fn enter_keeps_the_current_indentation() {
        let mut app = app();
        app.buffer = Buffer::from_text("  x");
        app.cursor = Cursor { line: 0, col: 3 };
        app.rebuild_wrap();
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.buffer.text(), "  x\n  ");
        assert_eq!(app.cursor, Cursor { line: 1, col: 2 });
    }

    #[test]
    fn undo_and_redo_restore_text_and_cursor() {
        let mut app = app();
        for ch in "ab".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        assert_eq!(app.buffer.text(), "ab");

        app.handle_key(ctrl('z'));
        assert_eq!(app.buffer.text(), "");
        assert_eq!(app.cursor, Cursor::new());

        app.handle_key(ctrl('y'));
        assert_eq!(app.buffer.text(), "ab");
        assert_eq!(app.cursor.col, 2);
    }

    #[test]
    fn save_writes_the_buffer_to_disk() {
        let dir = std::env::temp_dir().join(format!("mut-app-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note.tex");
        std::fs::write(&path, "abc").unwrap();

        let mut app = App::with_size(Some(path.clone()), 80, 24);
        app.handle_key(key(KeyCode::End));
        app.handle_key(key(KeyCode::Char('d')));
        app.handle_key(ctrl('s'));

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abcd");
        assert!(!app.buffer.modified());
        assert!(!app.history.is_modified());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deletion_joins_lines() {
        let mut app = app();
        app.buffer = Buffer::from_text("one\ntwo");
        app.cursor = Cursor { line: 0, col: 3 };
        app.rebuild_wrap();
        app.handle_key(key(KeyCode::Delete));
        assert_eq!(app.buffer.text(), "onetwo");
        assert_eq!(app.cursor.line, 0);
    }

    #[test]
    fn backspace_at_line_start_joins_the_previous_line() {
        let mut app = app();
        app.buffer = Buffer::from_text("one\ntwo");
        app.cursor = Cursor { line: 1, col: 0 };
        app.rebuild_wrap();
        app.handle_key(key(KeyCode::Backspace));
        assert_eq!(app.buffer.text(), "onetwo");
        assert_eq!(app.cursor, Cursor { line: 0, col: 3 });
    }

    #[test]
    fn shift_extends_a_selection() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta");
        app.rebuild_wrap();
        for _ in 0..5 {
            app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        assert_eq!(app.selected_text().as_deref(), Some("alpha"));
        assert_eq!(app.cursor.col, 5);
        assert_eq!(app.selection_range(), Some((0, 5)));
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta");
        app.rebuild_wrap();
        for _ in 0..5 {
            app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        app.handle_key(key(KeyCode::Char('x')));
        assert_eq!(app.buffer.text(), "x beta");
        assert!(app.selection_range().is_none());
        assert_eq!(app.cursor.col, 1);
    }

    #[test]
    fn backspace_deletes_the_selection_as_one_step() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta");
        app.rebuild_wrap();
        for _ in 0..5 {
            app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        app.handle_key(key(KeyCode::Backspace));
        assert_eq!(app.buffer.text(), " beta");
        app.handle_key(ctrl('z'));
        assert_eq!(app.buffer.text(), "alpha beta");
    }

    #[test]
    fn select_all_covers_the_whole_document() {
        let mut app = app();
        app.buffer = Buffer::from_text("one\ntwo");
        app.rebuild_wrap();
        app.handle_key(ctrl('a'));
        assert_eq!(app.selected_text().as_deref(), Some("one\ntwo"));
    }

    #[test]
    fn find_selects_the_next_match() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta alpha");
        app.rebuild_wrap();
        app.handle_key(ctrl('f'));
        for ch in "beta".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.selected_text().as_deref(), Some("beta"));
        assert_eq!(app.selection_range(), Some((6, 10)));
        assert!(app.prompt().is_none());
    }

    #[test]
    fn find_wraps_and_reports_a_miss() {
        let mut app = app();
        app.buffer = Buffer::from_text("alpha beta alpha");
        app.cursor = Cursor { line: 0, col: 14 };
        app.rebuild_wrap();
        app.handle_key(ctrl('f'));
        for ch in "alpha".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.selection_range(), Some((0, 5)));

        app.handle_key(ctrl('f'));
        for ch in "zzz".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.message(), Some("Not found"));
    }

    #[test]
    fn replace_all_is_one_undo_step() {
        let mut app = app();
        app.buffer = Buffer::from_text("foo bar foo");
        app.rebuild_wrap();
        app.handle_key(ctrl('r'));
        for ch in "foo".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        for ch in "qux".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(app.overlay(), Some(Overlay::Replace(_))));
        app.handle_key(key(KeyCode::Char('a')));
        assert_eq!(app.buffer.text(), "qux bar qux");

        app.handle_key(ctrl('z'));
        assert_eq!(app.buffer.text(), "foo bar foo");
    }

    #[test]
    fn escape_closes_the_prompt() {
        let mut app = app();
        app.handle_key(ctrl('f'));
        assert!(app.prompt().is_some());
        app.handle_key(key(KeyCode::Esc));
        assert!(app.prompt().is_none());
    }

    #[test]
    fn a_configured_binding_replaces_the_defaults() {
        let config: Config = toml::from_str(
            r#"
            [keys]
            "ctrl+d" = "file.save"
            "#,
        )
        .unwrap();

        let dir = std::env::temp_dir().join(format!("mut-keymap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bound.tex");
        std::fs::write(&path, "a").unwrap();

        let mut app = App::with_config(Some(path.clone()), 80, 24, config);
        app.handle_key(key(KeyCode::End));
        app.handle_key(key(KeyCode::Char('b')));

        app.handle_key(ctrl('s'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a");

        app.handle_key(key(KeyCode::Char('c')));
        app.handle_key(ctrl('d'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abc");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn palette_filters_and_runs_a_command() {
        let mut app = app();
        app.handle_key(ctrl('p'));
        assert!(matches!(app.overlay(), Some(Overlay::Palette(_))));
        let total = match app.overlay() {
            Some(Overlay::Palette(state)) => state.entries.len(),
            _ => 0,
        };
        assert!(total > 3);

        for ch in "save as".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        let entries = match app.overlay() {
            Some(Overlay::Palette(state)) => state.entries.len(),
            _ => 0,
        };
        assert_eq!(entries, 1);

        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(app.overlay(), Some(Overlay::FileDialog(_))));
    }

    #[test]
    fn escape_closes_the_palette() {
        let mut app = app();
        app.handle_key(ctrl('p'));
        assert!(app.overlay().is_some());
        app.handle_key(key(KeyCode::Esc));
        assert!(app.overlay().is_none());
    }

    #[test]
    fn help_opens_and_scrolls() {
        let mut app = app();
        app.handle_key(key(KeyCode::F(1)));
        assert!(matches!(app.overlay(), Some(Overlay::Help(_))));
        app.handle_key(key(KeyCode::Down));
        match app.overlay() {
            Some(Overlay::Help(state)) => assert_eq!(state.scroll, 1),
            _ => panic!("help expected"),
        }
        app.handle_key(key(KeyCode::Esc));
        assert!(app.overlay().is_none());
    }

    #[test]
    fn quit_works_while_an_overlay_is_open() {
        let mut app = app();
        app.handle_key(ctrl('p'));
        app.handle_key(ctrl('q'));
        assert!(!app.running);
    }

    #[test]
    fn ctrl_space_toggles_the_inspector() {
        let mut app = App::with_size(None, 120, 30);
        let before = app.text_width();
        app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        assert!(app.inspector.open);
        assert!(app.text_width() < before);
        app.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        assert!(!app.inspector.open);
        assert_eq!(app.text_width(), before);
    }

    #[test]
    fn a_failed_build_opens_the_problems_tab() {
        let mut app = App::with_size(None, 120, 30);
        app.build_manual = true;
        app.apply_report(BuildReport {
            success: false,
            pdf: None,
            synctex: None,
            problems: vec![Problem {
                line: 4,
                severity: Severity::Error,
                message: "Undefined control sequence".to_string(),
                path: None,
            }],
            log: vec!["! Undefined control sequence.".to_string()],
            elapsed: Duration::from_millis(3),
        });
        assert!(app.inspector.open);
        assert_eq!(app.inspector.tab, InspectorTab::Problems);
        assert!(matches!(app.build, BuildState::Failed { errors: 1, .. }));
    }

    #[test]
    fn enter_jumps_to_the_selected_problem() {
        let mut app = App::with_size(None, 120, 30);
        app.buffer = Buffer::from_text("one\ntwo\nthree");
        app.rebuild_wrap();
        app.problems = vec![Problem {
            line: 2,
            severity: Severity::Error,
            message: "bad".to_string(),
            path: None,
        }];
        app.inspector.open = true;
        app.inspector.tab = InspectorTab::Problems;
        app.focus = Focus::Inspector;

        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.cursor.line, 2);
        assert_eq!(app.focus, Focus::Editor);
    }

    #[test]
    fn inspector_keys_scroll_the_log() {
        let mut app = App::with_size(None, 120, 30);
        app.inspector.open = true;
        app.inspector.tab = InspectorTab::Log;
        app.focus = Focus::Inspector;
        app.build_log = (0..100).map(|n| format!("line {n}")).collect();

        app.handle_key(key(KeyCode::Up));
        assert_eq!(app.inspector.log_scroll, 3);
        app.handle_key(key(KeyCode::PageDown));
        assert_eq!(app.inspector.log_scroll, 0);
    }

    #[test]
    fn typing_schedules_an_automatic_build() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        let mut app = App::with_size(Some(path), 120, 30);
        app.setup = None;
        app.handle_key(key(KeyCode::Char('x')));
        assert!(app.build_due.is_some());
    }

    #[test]
    fn auto_build_can_be_disabled() {
        let config: Config = toml::from_str(
            r"
            [build]
            auto = false
            ",
        )
        .unwrap();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        let mut app = App::with_config(Some(path), 120, 30, config);
        app.handle_key(key(KeyCode::Char('x')));
        assert!(app.build_due.is_none());
    }

    #[test]
    fn shift_letters_are_inserted() {
        let mut app = app();
        app.handle_key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT));
        assert_eq!(app.buffer.text(), "A");
    }

    #[test]
    fn the_palette_offers_the_license() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.open_palette();
        let Some(Overlay::Palette(state)) = &app.overlay else {
            panic!("the palette should be open");
        };
        assert!(state
            .entries
            .iter()
            .any(|spec| spec.id == commands::LICENSE));
    }

    #[test]
    fn esc_in_the_editor_clears_a_selection_before_settings() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.focus = Focus::Editor;
        app.buffer = Buffer::from_text("one\ntwo");
        app.rebuild_wrap();
        app.handle_key(ctrl('a'));
        assert!(app.selection_range().is_some());
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.overlay.is_none());
        assert!(app.selection_range().is_none());
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(app.overlay, Some(Overlay::Settings(_))));
    }

    #[test]
    fn esc_in_the_editor_opens_the_settings() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.focus = Focus::Editor;
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(app.overlay, Some(Overlay::Settings(_))));
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert!(matches!(
            app.overlay,
            Some(Overlay::Settings(SettingsState { tab: 1, .. }))
        ));
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.overlay.is_none());
    }

    #[test]
    fn settings_change_values_and_cycle_themes() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.focus = Focus::Editor;
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        // Editor: left and right change the selected field.
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        let before = app.config.editor.tab_width;
        app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(app.config.editor.tab_width, before + 1);

        // Appearance: left and right cycle the theme.
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        let before = app.config.theme.name.clone();
        app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_ne!(app.config.theme.name, before);
        assert_ne!(app.theme.bg, crate::ui::theme::by_name(&before).bg);
    }

    #[test]
    fn resetting_keybindings_asks_first() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.config
            .keys
            .insert("ctrl+k".to_string(), "file.save".to_string());
        app.keymap = app.config.keymap();
        app.dispatch(commands::RESET_KEYS);
        assert!(matches!(app.overlay, Some(Overlay::ResetKeys)));
        assert!(!app.config.keys.is_empty());
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.config.keys.is_empty());
        app.dispatch(commands::RESET_KEYS);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.config.keys.is_empty());
        assert!(app.overlay.is_none());
    }

    #[test]
    fn the_keys_tab_captures_a_chord() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.focus = Focus::Editor;
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        for _ in 0..4 {
            app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        }
        let Some(Overlay::Settings(state)) = &app.overlay else {
            panic!("settings should be open");
        };
        assert_eq!(state.tab, 4);
        let command = REGISTRY[state.selected].id.to_string();
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        app.handle_key(ctrl('k'));
        assert_eq!(app.config.keys.get("ctrl+k"), Some(&command));
    }

    #[test]
    fn a_small_image_scales_up_to_fit_the_pane() {
        let image = ImageView {
            path: PathBuf::from("small.png"),
            name: "small.png".to_string(),
            width: 10,
            height: 10,
            frames: vec![ImageFrame {
                rgba: Arc::new(vec![0; 400]),
                delay: Duration::ZERO,
            }],
            frame: 0,
            next_frame: None,
            uploaded_frame: None,
            placement: None,
        };
        let rect = ratatui::layout::Rect::new(0, 0, 40, 20);
        let placement = image_geometry(&image, rect).expect("placement");
        assert!(placement.cells.0 > 10);
        assert!(placement.cells.1 > 10);
    }

    #[test]
    fn an_image_opens_in_the_editor_and_locks_focus_to_the_inspector() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/project");
        let image_path = root.join("figures/band-structure.png");
        let mut app = App::with_size(Some(image_path), 120, 30);
        app.setup = None;
        assert!(app.image.is_some());
        assert_eq!(app.focus, Focus::Inspector);

        app.handle_key(ctrl('1'));
        assert_eq!(app.focus, Focus::Inspector);

        app.open_document(&root.join("main.tex"), None);
        assert!(app.image.is_none());
        assert_eq!(app.focus, Focus::Editor);
        assert!(app
            .buffer
            .path()
            .is_some_and(|path| path.ends_with("main.tex")));
    }

    #[test]
    fn resizing_the_inspector_delays_the_preview() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.inspector.open = true;
        app.focus = Focus::Inspector;
        assert!(app.preview_due.is_none());
        app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        assert!(app.preview_due.is_some());
        assert!(app.preview_hidden);
        let first = app.preview_due;
        app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        assert!(app.preview_due >= first);
    }

    #[test]
    fn logical_arrows_walk_arabic_text() {
        let mut app = App::with_size(None, 80, 24);
        app.setup = None;
        app.buffer = Buffer::from_text("مرحبا");
        app.rebuild_wrap();
        for expected in 1..=5 {
            app.handle_key(key(KeyCode::Right));
            assert_eq!(app.cursor.col, expected);
        }
        for expected in (0..5).rev() {
            app.handle_key(key(KeyCode::Left));
            assert_eq!(app.cursor.col, expected);
        }
    }

    #[test]
    fn selecting_arabic_keeps_the_logical_text() {
        let mut app = App::with_size(None, 80, 24);
        app.setup = None;
        app.buffer = Buffer::from_text("مرحبا بالعالم");
        app.rebuild_wrap();
        app.handle_key(ctrl('a'));
        assert_eq!(app.selected_text().as_deref(), Some("مرحبا بالعالم"));
    }

    #[test]
    fn a_click_in_the_editor_places_the_cursor() {
        let mut app = App::with_size(None, 80, 24);
        app.setup = None;
        app.buffer = Buffer::from_text("hello\nworld");
        app.rebuild_wrap();
        let area = crate::ui::editor_rect(&app);
        let gutter = app.gutter_width();
        assert!(app.handle_editor_click(area.x + gutter + 2, area.y + 1));
        assert_eq!(app.cursor.line, 1);
        assert_eq!(app.cursor.col, 2);
    }

    #[test]
    fn an_arabic_click_lands_inside_the_run() {
        let mut app = App::with_size(None, 80, 24);
        app.setup = None;
        app.buffer = Buffer::from_text("مرحبا");
        app.rebuild_wrap();
        let area = crate::ui::editor_rect(&app);
        let gutter = app.gutter_width();
        assert!(app.handle_editor_click(area.x + gutter, area.y));
        assert_eq!(app.cursor.line, 0);
        assert!(app.cursor.col <= 5);
    }

    #[test]
    fn shift_arrows_resize_the_inspector_within_the_bounds() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.inspector.open = true;
        app.focus = Focus::Inspector;
        app.inspector.tab = InspectorTab::Problems;
        let before = app.inspector_width();
        app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        assert!(app.inspector_width() > before);
        for _ in 0..40 {
            app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        }
        assert!(u32::from(app.inspector_width()) <= 120 * 7 / 8);
        let tab_min = u32::from(crate::ui::inspector::minimum_tab_width(&app));
        for _ in 0..40 {
            app.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        assert_eq!(
            u32::from(app.inspector_width()),
            tab_min.max(120 / 8).max(1)
        );
    }

    #[test]
    fn a_narrow_window_keeps_the_tabs_visible() {
        let mut app = App::with_size(None, 60, 24);
        app.setup = None;
        app.inspector.open = true;
        let width = u32::from(app.inspector_width());
        let tab_min = u32::from(crate::ui::inspector::minimum_tab_width(&app));
        assert!(width >= tab_min.min(60));
        assert!(width <= 60);
    }

    #[test]
    fn shift_vertical_arrows_do_not_pan_the_preview() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.inspector.open = true;
        app.inspector.tab = InspectorTab::Preview;
        app.focus = Focus::Inspector;
        app.preview.zoom = 2.0;
        app.preview.pan = (0.5, 0.5);
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT));
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT));
        assert_eq!(app.preview.pan, (0.5, 0.5));
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_ne!(app.preview.pan, (0.5, 0.5));
    }

    #[test]
    fn a_zoomed_preview_asks_for_a_display_sized_crop() {
        let mut app = App::with_size(None, 120, 30);
        app.setup = None;
        app.inspector.open = true;
        let base = app.proxy_width();
        app.preview.zoom = 2.0;
        let crop = app.crop_width();
        assert!(crop >= base);
        assert!(crop <= MAX_CROP_WIDTH);
        app.preview.zoom = 8.0;
        assert!(app.crop_width() <= MAX_CROP_WIDTH);
    }

    #[test]
    fn preview_geometry_fits_the_page_and_crops_when_zoomed() {
        let mut app = App::with_size(None, 120, 40);
        let image = PreviewImage {
            png: Arc::new(vec![0; 8]),
            width: 800,
            height: 1000,
            page_width: 595.0,
            page_height: 842.0,
            page: 0,
            scale: RasterScale::Crop(800),
            night: false,
        };
        app.preview.image = Some(Arc::new(image));
        let rect = ratatui::layout::Rect::new(50, 2, 40, 30);

        let placed = app.preview_geometry(app.preview.image.as_ref().unwrap(), rect);
        assert_eq!(placed.source, (0, 0, 800, 1000));
        assert!(placed.cells.0 <= 40);
        assert!(placed.cells.1 <= 30);
        assert!(placed.at.0 >= rect.x && placed.at.1 >= rect.y);

        app.preview.zoom = 2.0;
        app.preview.pan = (1.0, 1.0);
        let zoomed = app.preview_geometry(app.preview.image.as_ref().unwrap(), rect);
        assert_eq!(zoomed.source, (400, 500, 400, 500));
    }

    #[test]
    fn inspector_tabs_switch_repeatedly() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        let mut app = App::with_size(Some(path), 120, 30);
        app.setup = None;
        let alt = |ch: char| KeyEvent::new(KeyCode::Char(ch), KeyModifiers::ALT);

        app.handle_key(alt('3'));
        assert_eq!(app.inspector.tab, InspectorTab::Preview);
        app.handle_key(alt('2'));
        assert_eq!(app.inspector.tab, InspectorTab::Log);
        app.handle_key(alt('3'));
        assert_eq!(app.inspector.tab, InspectorTab::Preview);
        app.handle_key(alt('1'));
        assert_eq!(app.inspector.tab, InspectorTab::Problems);
        app.handle_key(alt('3'));
        assert_eq!(app.inspector.tab, InspectorTab::Preview);
    }

    #[test]
    fn overlays_hide_the_preview() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        let mut app = App::with_size(Some(path), 120, 30);
        app.setup = None;
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::ALT));
        assert!(app.preview_visible());

        app.handle_key(ctrl('p'));
        assert!(matches!(app.overlay(), Some(Overlay::Palette(_))));
        assert!(!app.preview_visible());
        app.handle_key(key(KeyCode::Esc));
        assert!(app.preview_visible());

        app.handle_key(key(KeyCode::F(1)));
        assert!(matches!(app.overlay(), Some(Overlay::Help(_))));
        assert!(!app.preview_visible());
    }

    #[test]
    fn invert_toggles_the_page() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        let mut app = App::with_size(Some(path), 120, 30);
        app.setup = None;
        app.inspector.open = true;
        app.inspector.tab = InspectorTab::Preview;
        app.focus = Focus::Inspector;

        app.handle_key(key(KeyCode::Char('i')));
        assert!(app.preview.night);
        app.handle_key(key(KeyCode::Char('i')));
        assert!(!app.preview.night);
    }

    #[test]
    fn prefetch_warms_five_pages_each_side() {
        let mut app = App::with_size(None, 120, 30);
        let (tx, rx) = mpsc::channel();
        app.prefetch_tx = Some(tx);
        app.preview.pdf = Some(Arc::new(vec![1]));
        app.preview.pages = 12;
        app.preview.page = 5;
        app.preview.hash = 7;

        app.prefetch_preview();
        let mut pages: Vec<usize> = rx
            .try_iter()
            .inspect(|request| assert!(request.prefetch))
            .map(|request| request.page)
            .collect();
        pages.sort_unstable();
        assert_eq!(pages, vec![0, 1, 2, 3, 4, 6, 7, 8, 9, 10]);

        // The same page does not schedule the neighbours twice.
        app.prefetch_preview();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn reloads_a_clean_buffer_when_disk_changes() {
        let dir = std::env::temp_dir().join(format!(
            "mut-disk-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("paper.tex");
        std::fs::write(&path, "\\documentclass{article}\nOne\n").unwrap();
        let mut app = App::with_size(Some(path.clone()), 80, 24);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "\\documentclass{article}\nTwo\n").unwrap();

        app.check_disk();
        assert!(app.buffer.text().contains("Two"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_a_dirty_buffer_when_disk_changes() {
        let dir = std::env::temp_dir().join(format!(
            "mut-dirty-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("paper.tex");
        std::fs::write(&path, "\\documentclass{article}\nOne\n").unwrap();
        let mut app = App::with_size(Some(path.clone()), 80, 24);
        app.handle_key(key(KeyCode::Char('x')));
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "\\documentclass{article}\nTwo\n").unwrap();

        app.check_disk();
        assert!(app.buffer.text().starts_with('x'));
        assert!(app
            .message()
            .is_some_and(|message| message.contains("changed on disk")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switches_between_open_documents() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper");
        let paper = dir.join("paper.tex");
        let intro = dir.join("sections/01-introduction.tex");
        let mut app = App::with_size(Some(paper.clone()), 120, 30);

        app.open_document(&intro, Some(2));
        assert_eq!(app.buffer.path(), Some(intro.as_path()));
        assert_eq!(app.cursor.line, 2);
        assert_eq!(app.buffers.len(), 1);
        assert_eq!(app.buffers[0].buffer.path(), Some(paper.as_path()));

        app.open_document(&paper, None);
        assert_eq!(app.buffer.path(), Some(paper.as_path()));
        assert_eq!(app.buffers[0].buffer.path(), Some(intro.as_path()));
    }

    #[test]
    fn outline_covers_the_root_dependencies() {
        let paper = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/paper/paper.tex");
        let mut app = App::with_size(Some(paper), 120, 30);
        app.rebuild_outline();
        assert!(!app.outline.is_empty());
        assert!(app
            .outline
            .iter()
            .any(|item| item.title.contains("Introduction")));
    }

    #[test]
    fn configured_tab_width_is_used() {
        let config: Config = toml::from_str(
            r"
            [editor]
            tab_width = 2
            ",
        )
        .unwrap();
        let mut app = App::with_config(None, 80, 24, config);
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.buffer.text(), "  ");
    }

    #[test]
    fn the_git_worker_reports_a_new_repository() {
        let available = std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success());
        if !available {
            return;
        }
        let root = std::env::temp_dir().join(format!("mut-git-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        crate::project::scaffold::init(&root, false, Some("Test"), Some("test@example.com"))
            .unwrap();
        let entry = root.join("main.tex");
        let mut app = App::with_size(Some(entry), 120, 30);
        app.setup = None;
        for _ in 0..100 {
            app.poll_git();
            if app.git_status.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let status = app.git_status.as_ref().expect("git status");
        assert_eq!(status.branch, "main");
        let _ = std::fs::remove_dir_all(&root);
    }
    fn typed(app: &mut App, text: &str) {
        for ch in text.chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
    }

    #[test]
    fn tab_accepts_a_command_completion() {
        let mut app = app();
        typed(&mut app, "\\sec");
        assert!(app.completion.is_some());
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.buffer.line_str(0), "\\section{}");
        assert_eq!(app.cursor.col, 9);
    }

    #[test]
    fn enter_does_not_accept_a_completion() {
        let mut app = app();
        typed(&mut app, "\\sec");
        app.handle_key(key(KeyCode::Enter));
        assert!(app.completion.is_none());
        assert_eq!(app.buffer.text(), "\\sec\n");
    }

    #[test]
    fn ghost_text_shows_the_untyped_suffix() {
        let mut app = app();
        typed(&mut app, "\\sec");
        assert_eq!(app.ghost_text().as_deref(), Some("tion{}"));
    }

    #[test]
    fn environment_completion_supplies_the_closing_brace() {
        let mut app = app();
        typed(&mut app, "\\begin{fig");
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.buffer.line_str(0), "\\begin{figure}");
    }

    #[test]
    fn the_rich_environment_is_the_second_item() {
        let mut app = app();
        typed(&mut app, "\\begin{fig");
        app.handle_key(key(KeyCode::Down));
        app.handle_key(key(KeyCode::Tab));
        let text = app.buffer.text();
        assert!(text.starts_with("\\begin{figure}\n"));
        assert!(text.contains("\\caption{}"));
        assert!(text.contains("\\end{figure}"));
    }

    #[test]
    fn tab_walks_the_template_stops() {
        let mut app = app();
        typed(&mut app, "\\fra");
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.buffer.line_str(0), "\\frac{}{}");
        assert_eq!(app.cursor.col, 6);
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.cursor.col, 8);
    }

    #[test]
    fn argument_completion_uses_the_project_index() {
        let mut app = app();
        let mut index = CompletionIndex::baseline();
        index.labels.push("sec:intro".to_string());
        app.completion_index = Arc::new(index);
        app.buffer = Buffer::from_text("\\ref{sec:");
        app.cursor = Cursor { line: 0, col: 9 };
        app.refresh_completion();
        assert!(app.completion.is_some());
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.buffer.line_str(0), "\\ref{sec:intro}");
    }

    #[test]
    fn smart_enter_opens_and_closes_a_list() {
        let mut app = app();
        typed(&mut app, "\\begin{itemize}");
        app.handle_key(key(KeyCode::Enter));
        let text = app.buffer.text();
        assert!(text.contains("\\item "));
        assert!(text.trim_end().ends_with("\\end{itemize}"));
    }
    #[test]
    fn esc_closes_the_popup_and_keeps_it_closed() {
        let mut app = app();
        typed(&mut app, "\\sec");
        assert!(app.completion.is_some());
        app.handle_key(key(KeyCode::Esc));
        assert!(app.completion.is_none());
        app.prepare();
        assert!(app.completion.is_none());
        typed(&mut app, "t");
        assert!(app.completion.is_some());
    }

    #[test]
    fn arrow_navigation_closes_the_popup_without_reopening_it() {
        let mut app = app();
        typed(&mut app, "\\sec");
        assert!(app.completion.is_some());
        app.handle_key(key(KeyCode::Left));
        assert!(app.completion.is_none());
        app.prepare();
        assert!(app.completion.is_none());
    }

    #[test]
    fn math_symbols_complete() {
        let mut app = app();
        typed(&mut app, "\\inf");
        let labels: Vec<&str> = app
            .completion
            .as_ref()
            .unwrap()
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect();
        assert!(labels.contains(&"\\infty"));
        assert_eq!(labels[0], "\\infty");
    }

    #[test]
    fn big_operators_offer_scripts_once_typed() {
        let mut app = app();
        typed(&mut app, "\\sum");
        let state = app.completion.as_ref().expect("sum template");
        assert_eq!(state.items[0].label, "\\sum_{}^{}");
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.buffer.text(), "\\sum_{}^{}");
        assert_eq!(app.cursor.col, 6);
    }

    #[test]
    fn braces_pair_and_close() {
        let mut app = app();
        typed(&mut app, "{");
        assert_eq!(app.buffer.text(), "{}");
        assert_eq!(app.cursor.col, 1);
        typed(&mut app, "}");
        assert_eq!(app.buffer.text(), "{}");
        assert_eq!(app.cursor.col, 2);
    }

    #[test]
    fn dollars_become_display_math() {
        let mut app = app();
        typed(&mut app, "$");
        assert_eq!(app.buffer.text(), "$$");
        assert_eq!(app.cursor.col, 1);
        typed(&mut app, "$");
        assert_eq!(app.buffer.text(), "$$$$");
        assert_eq!(app.cursor.col, 2);
    }

    #[test]
    fn display_math_delimiters_pair() {
        let mut app = app();
        typed(&mut app, "\\[");
        assert_eq!(app.buffer.text(), "\\[\\]");
        assert_eq!(app.cursor.col, 2);
    }

    #[test]
    fn left_and_right_pair() {
        let mut app = app();
        typed(&mut app, "\\left(");
        assert_eq!(app.buffer.text(), "\\left(\\right)");
        assert_eq!(app.cursor.col, 6);
    }

    #[test]
    fn comments_do_not_pair() {
        let mut app = app();
        typed(&mut app, "text % ");
        typed(&mut app, "{");
        assert_eq!(app.buffer.text(), "text % {");
    }
    #[test]
    fn suggestions_can_be_turned_off_from_settings() {
        let mut app = app();
        app.overlay = Some(Overlay::Settings(SettingsState {
            tab: 1,
            field: 2,
            ..SettingsState::default()
        }));
        app.handle_key(key(KeyCode::Enter));
        assert!(!app.config.editor.suggestions);
        app.handle_key(key(KeyCode::Esc));
        typed(&mut app, "\\sec");
        assert!(app.completion.is_none());
        assert!(app.ghost_text().is_none());
    }

    #[test]
    fn ghost_text_can_be_turned_off_on_its_own() {
        let mut app = app();
        app.overlay = Some(Overlay::Settings(SettingsState {
            tab: 1,
            field: 3,
            ..SettingsState::default()
        }));
        app.handle_key(key(KeyCode::Enter));
        assert!(!app.config.editor.ghost_text);
        app.handle_key(key(KeyCode::Esc));
        typed(&mut app, "\\sec");
        assert!(app.completion.is_some());
        assert!(app.ghost_text().is_none());
    }
    #[test]
    fn settings_navigate_with_arrows_only() {
        let mut app = app();
        app.overlay = Some(Overlay::Settings(SettingsState {
            tab: 1,
            ..SettingsState::default()
        }));
        let field = |app: &App| match app.overlay() {
            Some(Overlay::Settings(state)) => state.field,
            _ => panic!("settings expected"),
        };
        app.handle_key(key(KeyCode::Char('l')));
        assert_eq!(field(&app), 0);
        app.handle_key(key(KeyCode::Down));
        assert_eq!(field(&app), 1);
    }
    #[test]
    fn save_as_writes_an_untitled_buffer() {
        let dir = std::env::temp_dir().join(format!("mut-save-as-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = app();
        app.buffer = Buffer::from_text("hello\n");
        app.overlay = Some(Overlay::FileDialog(FileDialogState::new(
            FileMode::SaveAs,
            dir.clone(),
            "notes.tex".to_string(),
        )));
        app.handle_key(key(KeyCode::Enter));
        let path = dir.join("notes.tex");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello\n");
        assert_eq!(app.buffer.path(), Some(path.as_path()));
        assert!(app.overlay().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_as_asks_before_overwriting() {
        let dir = std::env::temp_dir().join(format!("mut-overwrite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.tex");
        std::fs::write(&path, "old").unwrap();
        let mut app = app();
        app.buffer = Buffer::from_text("new");
        app.overlay = Some(Overlay::FileDialog(FileDialogState::new(
            FileMode::SaveAs,
            dir.clone(),
            "notes.tex".to_string(),
        )));
        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(app.overlay(), Some(Overlay::Confirm(_))));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_without_a_path_opens_save_as() {
        let mut app = app();
        app.handle_key(ctrl('s'));
        match app.overlay() {
            Some(Overlay::FileDialog(state)) => {
                assert_eq!(state.mode, FileMode::SaveAs);
                assert_eq!(state.input, "untitled.tex");
            }
            _ => panic!("save as dialog expected"),
        }
    }

    #[test]
    fn open_dialog_loads_a_file() {
        let dir = std::env::temp_dir().join(format!("mut-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("paper.tex");
        std::fs::write(&path, "\\documentclass{article}\n").unwrap();
        let mut app = app();
        app.overlay = Some(Overlay::FileDialog(FileDialogState::new(
            FileMode::Open,
            dir.clone(),
            "paper.tex".to_string(),
        )));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.buffer.path(), Some(path.as_path()));
        assert!(app.overlay().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn save_as_shortcut_opens_the_dialog() {
        let mut app = app();
        app.handle_key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));
        match app.overlay() {
            Some(Overlay::FileDialog(state)) => assert_eq!(state.mode, FileMode::SaveAs),
            _ => panic!("save as dialog expected"),
        }
    }
    #[test]
    fn new_and_cycle_buffers() {
        let mut app = app();
        app.buffer = Buffer::from_text("first\n");
        app.buffer.set_name(Some("first".to_string()));
        app.handle_key(ctrl('n'));
        assert_eq!(app.buffer.display_name(), "untitled");
        assert_eq!(app.buffers.len(), 1);
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::CONTROL));
        assert_eq!(app.buffer.display_name(), "first");
    }

    #[test]
    fn closing_a_clean_buffer_returns_to_the_previous_one() {
        let mut app = app();
        app.buffer = Buffer::from_text("first\n");
        app.buffer.set_name(Some("first".to_string()));
        app.handle_key(ctrl('n'));
        app.handle_key(ctrl('w'));
        assert_eq!(app.buffer.display_name(), "first");
    }

    #[test]
    fn closing_a_dirty_buffer_can_discard() {
        let mut app = app();
        app.buffer = Buffer::from_text("changed\n");
        app.buffer.set_modified(true);
        app.handle_key(ctrl('w'));
        assert!(matches!(app.overlay(), Some(Overlay::Dirty(_))));
        app.handle_key(key(KeyCode::Char('d')));
        assert!(app.overlay().is_none());
        assert!(!app.buffer.modified());
        assert!(app.buffer.text().is_empty());
    }

    #[test]
    fn closing_a_dirty_buffer_can_save() {
        let dir = std::env::temp_dir().join(format!("mut-close-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.tex");
        let mut app = app();
        app.buffer = Buffer::from_text("changed\n");
        app.buffer.set_path(Some(path.clone()));
        app.buffer.set_modified(true);
        app.handle_key(ctrl('w'));
        app.handle_key(key(KeyCode::Char('s')));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "changed\n");
        assert!(app.buffer.text().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quitting_with_changes_can_cancel_or_discard() {
        let mut app = app();
        app.buffer = Buffer::from_text("changed\n");
        app.buffer.set_modified(true);
        app.handle_key(ctrl('q'));
        assert!(matches!(app.overlay(), Some(Overlay::Dirty(_))));
        app.handle_key(key(KeyCode::Esc));
        assert!(app.running);
        app.handle_key(ctrl('q'));
        app.handle_key(key(KeyCode::Char('d')));
        assert!(!app.running);
    }
    #[test]
    fn auto_save_writes_a_path_backed_buffer() {
        let dir = std::env::temp_dir().join(format!("mut-autosave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("paper.tex");
        std::fs::write(&path, "old").unwrap();
        let mut app = app();
        app.workspace = crate::fs::workspace::Workspace::discover(&dir);
        app.buffer = Buffer::from_text("new");
        app.buffer.set_path(Some(path.clone()));
        app.buffer.set_modified(true);
        app.active_stamp = stamp(&path);
        app.config.editor.recovery = false;
        app.auto_save();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!app.buffer.modified());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crash_snapshot_is_offered_at_startup() {
        let dir = std::env::temp_dir().join(format!("mut-recovery-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("paper.tex");
        std::fs::write(&path, "disk").unwrap();
        let mut app = app();
        app.workspace = crate::fs::workspace::Workspace::discover(&dir);
        let snapshot = Snapshot::current(
            Some(&path),
            "paper.tex".into(),
            "recovered text".into(),
            (0, 3),
            0,
            None,
            true,
        );
        let store = recovery::session_dir(&dir);
        recovery::write(&store, &snapshot).unwrap();
        app.recovery_checked = false;
        app.check_recovery();
        assert!(matches!(app.overlay(), Some(Overlay::Recovery(_))));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.buffer.text(), "recovered text");
        assert_eq!(app.buffer.path(), Some(path.as_path()));
        assert!(app.buffer.modified());
        let _ = recovery::list(&store);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn new_file_dialog_creates_and_opens() {
        let dir = std::env::temp_dir().join(format!("mut-new-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = app();
        app.overlay = Some(Overlay::FileDialog(FileDialogState::new(
            FileMode::NewFile,
            dir.clone(),
            "new.tex".to_string(),
        )));
        app.handle_key(key(KeyCode::Enter));
        let path = dir.join("new.tex");
        assert!(path.is_file());
        assert_eq!(app.buffer.path(), Some(path.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_folder_dialog_creates_a_directory() {
        let dir = std::env::temp_dir().join(format!("mut-new-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = app();
        app.overlay = Some(Overlay::FileDialog(FileDialogState::new(
            FileMode::NewFolder,
            dir.clone(),
            "chapters".to_string(),
        )));
        app.handle_key(key(KeyCode::Enter));
        assert!(dir.join("chapters").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_dialog_moves_the_file() {
        let dir = std::env::temp_dir().join(format!("mut-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.tex");
        std::fs::write(&path, "x").unwrap();
        let mut app = app();
        app.buffer = Buffer::from_text("x");
        app.buffer.set_path(Some(path.clone()));
        let mut dialog = FileDialogState::for_rename(&path);
        dialog.input = "new.tex".to_string();
        app.overlay = Some(Overlay::FileDialog(dialog));
        app.handle_key(key(KeyCode::Enter));
        assert!(!path.exists());
        assert!(dir.join("new.tex").is_file());
        assert_eq!(app.buffer.path(), Some(dir.join("new.tex").as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_confirmation_removes_the_file() {
        let dir = std::env::temp_dir().join(format!("mut-delete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.tex");
        std::fs::write(&path, "x").unwrap();
        let mut app = app();
        app.overlay = Some(Overlay::Confirm(ConfirmState {
            subject: "Delete?".to_string(),
            detail: String::new(),
            action: ConfirmAction::Delete(path.clone()),
            return_to: None,
        }));
        app.handle_key(key(KeyCode::Enter));
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_uses_a_copy_name() {
        let dir = std::env::temp_dir().join(format!("mut-duplicate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("paper.tex");
        std::fs::write(&path, "x").unwrap();
        let mut app = app();
        app.duplicate_path(&path);
        assert!(dir.join("paper copy.tex").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn rename_rewrites_project_references() {
        let dir = std::env::temp_dir().join(format!("mut-ref-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sections")).unwrap();
        let main = dir.join("main.tex");
        std::fs::write(
            &main,
            "\\documentclass{article}\n\\begin{document}\n\\input{sections/old}\n\\end{document}\n",
        )
        .unwrap();
        let old = dir.join("sections/old.tex");
        std::fs::write(&old, "old\n").unwrap();
        let mut app = app();
        app.workspace = crate::fs::workspace::Workspace::discover(&dir);
        let mut dialog = FileDialogState::for_rename(&old);
        dialog.input = "new.tex".to_string();
        app.overlay = Some(Overlay::FileDialog(dialog));
        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(app.overlay(), Some(Overlay::Confirm(_))));
        app.handle_key(key(KeyCode::Enter));
        assert!(!old.exists());
        assert!(dir.join("sections/new.tex").is_file());
        let text = std::fs::read_to_string(&main).unwrap();
        assert!(text.contains("\\input{sections/new}"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_stops_when_a_reference_file_is_dirty() {
        let dir = std::env::temp_dir().join(format!("mut-ref-dirty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sections")).unwrap();
        let main = dir.join("main.tex");
        std::fs::write(&main, "\\documentclass{article}\n\\input{sections/old}\n").unwrap();
        let old = dir.join("sections/old.tex");
        std::fs::write(&old, "old\n").unwrap();
        let mut app = app();
        app.workspace = crate::fs::workspace::Workspace::discover(&dir);
        app.buffer = Buffer::load(&main).unwrap();
        app.buffer.set_modified(true);
        let mut dialog = FileDialogState::for_rename(&old);
        dialog.input = "new.tex".to_string();
        app.overlay = Some(Overlay::FileDialog(dialog));
        app.handle_key(key(KeyCode::Enter));
        assert!(old.exists());
        assert!(app
            .message()
            .is_some_and(|message| message.contains("Save")));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn find_next_and_previous_advance_and_wrap() {
        let mut app = app();
        app.buffer = Buffer::from_text("foo bar foo");
        app.rebuild_wrap();
        app.handle_key(ctrl('f'));
        for ch in "foo".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.selection_range(), Some((0, 3)));
        app.handle_key(key(KeyCode::F(3)));
        assert_eq!(app.selection_range(), Some((8, 11)));
        app.handle_key(KeyEvent::new(KeyCode::F(3), KeyModifiers::SHIFT));
        assert_eq!(app.selection_range(), Some((0, 3)));
    }

    #[test]
    fn replace_can_run_one_match_at_a_time() {
        let mut app = app();
        app.buffer = Buffer::from_text("foo bar foo");
        app.rebuild_wrap();
        app.handle_key(ctrl('r'));
        for ch in "foo".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        for ch in "qux".chars() {
            app.handle_key(key(KeyCode::Char(ch)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(app.overlay(), Some(Overlay::Replace(_))));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.buffer.text(), "qux bar foo");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.buffer.text(), "qux bar qux");
        assert!(app.overlay().is_none());
    }

    #[test]
    fn files_right_enters_a_directory_and_left_returns() {
        let dir = std::env::temp_dir().join(format!("mut-files-arrows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sections")).unwrap();
        std::fs::write(dir.join("main.tex"), "\\documentclass{article}\n").unwrap();
        std::fs::write(dir.join("sections/a.tex"), "x\n").unwrap();
        let mut app = app();
        app.workspace = crate::fs::workspace::Workspace::discover(&dir);
        let index = app
            .workspace
            .entries()
            .iter()
            .position(|entry| entry.path == dir.join("sections"))
            .expect("sections entry");
        app.workspace.selected = index;
        assert!(app.file_action(KeyCode::Right));
        assert_eq!(
            app.workspace
                .selected_entry()
                .map(|entry| entry.path.clone()),
            Some(dir.join("sections/a.tex"))
        );
        assert!(app.file_action(KeyCode::Left));
        assert_eq!(
            app.workspace
                .selected_entry()
                .map(|entry| entry.path.clone()),
            Some(dir.join("sections"))
        );
        assert!(app.file_action(KeyCode::Left));
        assert!(!app
            .workspace
            .expanded()
            .any(|path| path == &dir.join("sections")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
