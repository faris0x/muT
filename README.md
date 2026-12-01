<p align="center">
  <img src="assets/readme/hero.png" alt="Meet μT, the modern terminal LaTeX studio" width="100%">
</p>

<p align="center">
  A terminal LaTeX studio.<br>
  Write, build, preview and inspect a paper in one process.<br>
  One window, with its own engine and page.
</p>

<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="#why-μt">Why μT</a> ·
  <a href="#the-workspace">The workspace</a> ·
  <a href="#projects">Projects</a> ·
  <a href="#keys">Keys</a> ·
  <a href="#build-and-release">Build</a>
</p>

<p align="center">
  <a href="https://github.com/faris0x/muT/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/faris0x/muT/actions/workflows/ci.yml/badge.svg?branch=v2"></a>
  <a href="https://github.com/faris0x/muT/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/faris0x/muT?include_prereleases"></a>
  <a href="https://github.com/faris0x/muT/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/faris0x/muT?style=flat&logo=github"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0-only" src="https://img.shields.io/badge/license-AGPL--3.0--only-blue.svg"></a>
  <a href="https://aur.archlinux.org/packages/mut"><img alt="AUR version" src="https://img.shields.io/aur/version/mut"></a>
  <a href="#requirements"><img alt="TeX not required" src="https://img.shields.io/badge/TeX-not%20required-2f9e44"></a>
</p>

## Why μT

<table>
<tr>
<td width="33%" valign="top">
  <img src="assets/readme/preview.png" alt="μT editing Arabic in Kitty with the PDF page beside it" width="100%"><br>
  <b>The page, in the terminal</b><br>
  A real PDF preview rendered through the Kitty graphics protocol. Zoom, pan,
  turn pages, invert it for a dark room, and click the page to reach the source
  line.
</td>
<td width="33%" valign="top">
  <img src="assets/readme/speed.png" alt="A close-up of the μT editor with a 12 ms build in the status line" width="100%"><br>
  <b>Edits in milliseconds</b><br>
  The engine runs in process. Text is highlighted by a hand-written scanner,
  wrapping is lazy, and bidi work follows the visible rows.
</td>
<td width="33%" valign="top">
  <img src="assets/readme/arabic.png" alt="μT editing an Arabic paper with shaped text and an Arabic PDF preview" width="100%"><br>
  <b>Arabic, properly</b><br>
  Contextual shaping, lam-alef, ZWNJ, combining marks and the Unicode bidi
  algorithm. The editor stays logical while the screen reads right to left.
</td>
</tr>
</table>

μT is a complete LaTeX workspace for the terminal: an editor with
LaTeX-aware completion, an embedded TeX engine, a live page, project checks,
Git, file management and crash recovery. There is no external TeX install and
no second window to keep in sync.

## Metrics

Measured with the release profile on the development machine. The benchmarks
are described in [`docs/benchmarks.md`](docs/benchmarks.md).

| Path | Time |
|---|---:|
| Syntax colour, full 720-line paper | 0.20 ms |
| Wrap 2,000 mixed Arabic and Latin lines | 2.4 ms |
| Bidi for 50 visible rows | 0.6 ms |
| Warm preview page turn | ~5 ms |
| Completion index | 4,900+ commands and environments |
| Automated tests | 350+ |

## Status

μT 2.0.0 has taken many iterations, and I can now say that I am happy with its
state for this major release. The editor, embedded engine, Shelf file
packs, Arabic and XeLaTeX, live preview, SyncTeX, project checks, Git,
completion, file management, atomic saves, auto-save and crash recovery are in
place. The released 1.x editor lives on the `v1-archive` branch.

## Get started

Download the package for your distribution from the
[latest release](https://github.com/faris0x/muT/releases), then install it:

```bash
# Arch
sudo pacman -U mut-2.0.0-1-x86_64.pkg.tar.zst

# Debian or Ubuntu
sudo apt install ./mut_2.0.0-1noble_amd64.deb

# Fedora
sudo dnf install ./mut-2.0.0-1.x86_64.rpm

# Alpine
sudo apk add --allow-untrusted ./mut-2.0.0-1.x86_64.apk
```

Arch users can build the source package from the AUR:

```bash
yay -S mut
```

Start a paper:

```bash
mut init my-paper
cd my-paper
mut
```

Or open an existing document directly:

```bash
mut path/to/paper.tex
```

`mut init` writes a checked project layout, creates a Git repository and makes
the first commit. `mut` opens the editor. The first build downloads the TeX
files and fonts the document uses from Shelf and keeps them, so later builds
work offline.

## The workspace

The editor owns the left of the screen. The inspector on the right shows the
compiled page, problems, the build log, the file tree, the outline or Git.
`Ctrl+Space` toggles it, and `Alt+1` through `Alt+6` jump straight to a tab.

### LaTeX-aware completion

Completion is built from LaTeX syntax and context. Typing `\`
offers control sequences; `\begin{` and `\end{` offer environments; the
arguments of `\usepackage`, `\ref`, `\cite`, `\input` and `\includegraphics`
offer packages, labels, keys, files and images.

The index starts with the kernel, the standard classes and a broad package
set, then adds the project's own definitions and every package the
document loads. Suggestions rank by common usage, frequency in the project and
math context. A full command is hidden once typed, while a template such as
`\sum_{}^{}` stays because it still adds the scripts. Tab accepts the popup or
the dim ghost text; Enter inserts a newline and never accepts. See
[`docs/completion.md`](docs/completion.md).

Delimiters pair as you type: `{}`, `[]`, `$…$`, `$$…$$`, `\[…\]`, `\(…\)` and
`\left(…\right)`. Typing a closer steps over the one already there.

### Arabic and bidi

The editor opens any UTF-8 file. Arabic is shaped into contextual forms and
laid out with the Unicode bidi algorithm. The line box stays anchored at the
left while runs are ordered visually, and the cursor and selection still count
logical characters. The same shaping is used for Arabic section titles in the
status breadcrumb and outline.

XeLaTeX projects use `fontspec` and fonts from Shelf. No system font setup and
no TeX installation are involved.

### Preview and SyncTeX

The Preview tab renders the PDF with hayro and places the page through the
Kitty graphics protocol. Fit-page uploads are sized to the pane, so a page turn
takes about five milliseconds once neighbouring pages are warm. Zoomed views
are rasterized at screen density, so the page stays as legible zoomed in as it
is when fitted. A click in the preview jumps to the source line with SyncTeX.

The editor also opens images. PNG, JPEG, GIF, WebP, BMP and TIFF are decoded
and shown in the same pane. GIFs animate at their own delays and images scale
in both directions.

### Files, buffers and safety

`Ctrl+N` opens an untitled buffer, `Ctrl+Tab` cycles open buffers and `Ctrl+W`
closes one. Closing or quitting with unsaved text offers Save, Discard or
Cancel. The command palette's Switch buffer lists every open buffer.

The Files tab creates, renames, duplicates and deletes files and folders.
Renaming offers to rewrite `\input`, `\include`, `\includegraphics`,
`\bibliography` and the other path commands across the project. The file
dialog lists directories first, hides dotfiles, completes with Tab and asks
before overwriting.

Saves are atomic: μT writes a temporary file beside the target, flushes it,
then renames it. A crash cannot leave a half-written file. The first save of a
path in a session keeps a backup in the cache. Modified buffers leave crash
snapshots after a short pause, and a recovery card offers them at the next
start. Auto-save, its delay and crash recovery are settings in the Editor tab.

### Git

When the project is its own Git repository, the branch and ahead/behind counts
sit in the status line, the Files tree carries change markers, and the gutter
marks added and changed lines after a save. The Git tab lists changes; Enter
shows a diff, `s` stages, `S` stages everything, `u` unstages, `c` opens a
commit card, `l` shows the file's log and `b` shows blame. Every Git call runs
on a worker thread.

### Search

`Ctrl+F` opens Find with the last query filled in. `F3` and `Shift+F3` move to
the next and previous match. `Ctrl+R` runs an interactive replace: Enter
replaces the current match, `n` skips it, and `a` replaces the remaining
matches.

### Settings

Esc in the editor opens Settings. About is a centred identity card with the
version, credit, licence and GitHub link. Tab switches section, Up and Down
pick a field, and Left and Right change it. The line under the fields explains
the selected setting.

Editor handles tab width, scrolloff, completion, ghost text, auto-save, its
delay and crash recovery. Build handles automatic builds and the delay.
Appearance cycles frost, ember, paper and monochrome live. Keys lists every
command; Enter then a chord fully reassigns it. Every change is written to
`$XDG_CONFIG_HOME/mut/config.toml`, never to a project file.

## Projects

A project is a directory with a `mutproject.toml`, checked against a fixed
layout. See [`docs/project-spec.md`](docs/project-spec.md).

```toml
schema = 1

[project]
entrypoints = ["main.tex"]
default = "main.tex"

[build]
shell_escape = false
engine = "pdflatex"         # pdflatex or xelatex
```

`engine = "xelatex"` switches the embedded engine for `fontspec` and Arabic.
Shelf provides the fonts, so no system fonts or TeX installation are needed.
`shell_escape = true` lets `\write18` run commands from the document through
child processes. Minted needs it, and the tools it calls must be on `PATH`.

The root holds `.gitignore`, `.editorconfig`, `README.md`, `mutproject.toml`,
the declared entrypoints and the content directories `sections/`, `figures/`,
`data/`, `bib/`, `sty/`, `scripts/` and generated `build/`. Section files carry
an order prefix, `01-introduction.tex`. Paths are root-relative:
`\input{sections/01-introduction}`, `\includegraphics{figures/plot}`,
`\bibliography{bib/refs}`.

Figures written in TeX live inline in a section file. PhiTeX rebuilds the
paper quickly, so there is no separate figure build.

| Command | Does |
|---|---|
| `mut` | Open the editor |
| `mut init [path]` | Scaffold a project and make the first commit |
| `mut check [path]` | Strict layout and reference check; needs Git |
| `mut build [entrypoint]` | Write `build/<stem>.pdf` |

`mut check` prints `path:line: severity: rule: message` for every violation and
exits 1 on an error. The editor shows the same issues in Problems, and Enter
opens the file. Editing, building and preview never require Git. Without a
repository, the editor shows a setup card once and keeps working.

## Keys

| Key | Action |
|---|---|
| `Ctrl+N` / `Ctrl+W` | New buffer / close buffer |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous buffer |
| `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` | Open / save / save as |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+A`, `Ctrl+C`, `Ctrl+X`, `Ctrl+V` | Select all, copy, cut, paste |
| `Ctrl+F` / `F3` / `Shift+F3` | Find / next / previous |
| `Ctrl+R` | Interactive replace |
| `Ctrl+P` / `F1` | Command palette / keybindings |
| `Ctrl+B` | Build |
| `Ctrl+Space` | Toggle the inspector |
| `Ctrl+1` / `Ctrl+2` | Focus editor / inspector |
| `Alt+1` … `Alt+6` | Inspector: problems, log, preview, files, outline, git |
| `+` / `-` / `0` | Zoom in / out / fit the preview |
| `PgUp` / `PgDn` | Previous / next page in the preview |
| Arrow keys | Pan the preview when zoomed |
| `i` | Invert the preview |
| `Shift+Left` / `Shift+Right` | Widen / narrow the inspector |
| `Enter` / `Tab` / `Esc` | Newline / accept completion / close or Settings |

Press `F1` for the generated card with every command and its current chord.
Bindings are resolved from the command registry, so every action has a stable
id. A command named in `[keys]` is fully reassigned: its defaults are dropped
and the configured chord replaces them.

## Configuration

`$XDG_CONFIG_HOME/mut/config.toml` is created on first run.

```toml
[theme]
name = "frost"              # frost, ember, paper or monochrome

[editor]
tab_width = 4
scrolloff = 4
suggestions = true
ghost_text = true
auto_save = true
auto_save_ms = 1500
recovery = true

[build]
auto = true
delay_ms = 250

[keys]
# Any command id can gain a key. Defaults stay bound.
# "ctrl+k" = "file.save"
```

## Build and release

Build from source with Rust 1.90 or newer:

```bash
cargo build --release
./target/release/mut
```

During development:

```bash
cargo run --
cargo test
cargo clippy --all-targets -- -D warnings
```

GitHub releases carry native packages built by YAP: `.pkg.tar.zst` for Arch,
`.deb`, `.rpm` and `.apk`. The packages contain a static musl binary, so users
need no Rust toolchain and no TeX installation.

```bash
scripts/package.sh 2.0.0
```

The script builds the static archive, writes its checksum into
`packaging/yap/PKGBUILD`, and runs YAP for Arch, Alpine, Ubuntu, Debian and
Fedora. The AUR `mut` package remains a source build from the release tag.

## Requirements

- A terminal with the Kitty graphics protocol. Kitty is the supported terminal.
- Kitty users need `force_ltr yes` in `kitty.conf`. μT applies the bidi
  algorithm itself, and without that option Kitty reverses Arabic a second time
  through HarfBuzz.
- Rust 1.90 or newer to build from source.
- No TeX installation. The first build fetches the files and fonts the document
  uses from Shelf and caches them; later builds work offline.

`git` is optional for editing, building and previewing. `mut check` and
`mut init` use it when present.

## Logs and fixtures

The TUI cannot write to stderr, so diagnostics go to
`$XDG_CACHE_HOME/mut/mut.log`. Set `MUT_LOG=debug` for more detail.

`testdata/paper` is a small paper with structure, maths, a figure, a table,
cross references and a bibliography. `testdata/paper/broken.tex` fails on
purpose. `testdata/arabic/arabic.tex` is a XeLaTeX fixture for the bidi work.

```bash
./target/release/mut testdata/paper/paper.tex
```

## Licence

AGPL-3.0-only. The embedded engine, PhiTeX, is also AGPL-3.0-only. See
[`LICENSE`](LICENSE) and [`NOTICE`](NOTICE).

Some sections of code were written in part or wholly using generative AI,
including completion indexing, project scaffolding, documentation and release
tooling. All generated work was reviewed, tested and edited by the maintainer.
