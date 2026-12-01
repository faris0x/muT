# μT

A terminal LaTeX studio. One process, no external TeX installation, no second
PDF viewer.

μT is being rewritten for version 2. The `v2` branch is the work in progress.
The released 1.x editor lives on `v1-archive` and in the `v1.1.0` tag.

## Status

μT 2.0 is at release-candidate stage. The editor, embedded engine, Shelf file
packs, Arabic and XeLaTeX support, live preview, SyncTeX, project layer, Git,
context-aware completion, file management, atomic saves, autosave and crash
recovery are in place. PhiTeX
runs in process. Its files come from Shelf, which serves TeX Live's files in
packs, so no TeX installation is needed. Edits rebuild automatically after a
short pause, in tens of milliseconds once the session is warm. The inspector's
Preview tab shows the page, rendered with hayro and placed through the Kitty
graphics protocol, with zoom and pan. Fit-page uploads are sized to the pane,
so a page turn takes about five milliseconds once the neighbouring pages are
warm. A click in the preview jumps to the source line with SyncTeX. The frame
title is ordinary terminal text. Fit-page and zoomed views are rasterized at
screen density, so a page stays as legible zoomed in as it is when fitted.

A project is a directory with a `mutproject.toml`, and it is checked against a
fixed layout. See `docs/project-spec.md`.

```bash
mut init            # scaffold a project and make the first commit
mut check           # strict layout and reference check; needs Git
mut build           # write build/main.pdf
mut                 # open the editor
```

`mut check` requires Git and a repository rooted at the project. Editing,
building and preview never do. Without a repository, the editor shows a setup
card once per session and keeps working either way.

## Keys

| Key | Action |
|---|---|
| `Ctrl+N` | New buffer |
| `Ctrl+W` | Close the active buffer |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous open buffer |
| `Ctrl+S` | Save, or Save As for an untitled buffer |
| `Ctrl+Shift+S` | Save as |
| `Ctrl+O` | Open a file |
| `Ctrl+Q` | Quit |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+A` | Select all |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste |
| `Ctrl+F` | Find, pre-filled with the last query |
| `F3` / `Shift+F3` | Find next / previous |
| `Ctrl+R` | Replace one match at a time |
| `Ctrl+P` | Command palette |
| `F1` | Keybindings |
| `Ctrl+B` | Build the document |
| `Ctrl+Space` | Toggle the inspector |
| `Ctrl+1` / `Ctrl+2` | Focus editor / inspector |
| `Alt+1` / `Alt+2` / `Alt+3` | Inspector: problems / log / preview |
| `Alt+4` / `Alt+5` | Inspector: files / outline |
| `Alt+6` | Inspector: git |
| `+` / `-` / `0` | Zoom in / out / fit (preview) |
| `PgUp` / `PgDn` | Previous / next page (preview) |
| Arrow keys | Pan (preview, when zoomed) |
| `i` | Invert the page (preview) |
| `Shift+Left` / `Shift+Right` | Widen / narrow the right pane (inspector focus) |
| Enter on an image in Files | View it in the editor, inspector focus |
| Click in the editor | Place the cursor |
| Click in the preview | Jump to the source line |
| Arrows, `Home`, `End`, `PgUp`, `PgDn` | Move |
| `Shift` with movement | Extend selection |
| `Enter` | New line, keeping the indentation; opens the body after `\begin{...}` |
| `Tab` | Accept a completion, visit the next template stop, else four spaces |
| `Esc` | Close the completion popup, clear a selection, otherwise open Settings |
| `Tab` / `Shift+Tab` in Settings | Next / previous tab |
| `f` in the license | Switch between the summary and the full terms |
| `Alt+L` | Open the licence |
| `Ctrl+Alt+R` | Reset keybindings, after a confirmation card |

Completion is LaTeX-aware, never plain word completion. Typing `\` offers
control sequences, `\begin{` and `\end{` offer environments, and the
arguments of `\usepackage`, `\ref`, `\cite`, `\input` and
`\includegraphics` offer packages, labels, keys, files and images. The index
starts from the kernel, the standard classes and a broad package set, then
adds the project's own `\newcommand`/`\newenvironment` definitions and every
package the document loads. Labels, BibTeX keys and file names come from the
project. The popup shows signatures and descriptions, ranked by common usage,
frequency in the project and math context. A command you have typed in full is
hidden; a template such as `\sum_{}^{}` stays because it still adds the
scripts. The best match also appears as dim ghost text after the cursor. Tab accepts the selection or the
ghost; Enter closes the popup and inserts a newline, never a completion. Inside
a finished template, Tab walks the argument stops. Environments come plain and
with a skeleton, the latter marked `*`; the skeleton fills in `\centering`,
`\caption`, `\label` and list items where they belong. See
`docs/completion.md`.

Delimiters pair as you type. `{` and `[` close themselves, `$` becomes inline
math and a second `$` promotes the pair to display math, `\[` and `\(` open
the matching display and inline math, and `\left(` supplies `\right)`.
Typing a closing delimiter steps over the one already there. Pairing stays off
inside comments, verbatim blocks and replaced selections.

The editor opens any UTF-8 file. Arabic is shaped into its contextual forms and
laid out with the Unicode bidi algorithm: runs are ordered visually while the
line box stays anchored at the left, and the cursor and selection still count
logical characters. The same shaping is used for Arabic section titles in the
status breadcrumb and outline. Arrow keys move logically. XeLaTeX projects can then set
Arabic with `fontspec` and Amiri from Shelf. Opening a `.tex` file discovers its
root, so an included section opens inside the paper that includes it. The Files tab shows
the workspace tree; `r` makes a selected document the root and `f` filters the
tree. `n` creates a file, `N` creates a folder, `F2` renames, `Delete` removes
with confirmation and `d` duplicates a file beside the original. Renaming a
file or folder offers to update `\input`, `\include`, `\includegraphics`,
`\bibliography` and the other path commands across the project. The Outline tab lists sections, floats, equations and labels, and Enter
jumps to the source. Open files, cursors and expanded directories are restored
on the next start. Unsaved edits in an included section reach the next build
without saving; files changed on disk are reread, and a clean buffer reloads
while a dirty one keeps its text.

When the project is its own Git repository, the branch and ahead/behind counts
sit in the status line, the Files tree carries change markers, and the editor
gutter marks added and changed lines after a save. The Git tab lists changes;
the two-letter code is index then worktree, so `M.` is staged and `.M` is only
in the working tree. Enter shows a diff, `s` stages, `S` stages everything,
`u` unstages, `c` opens a commit card, `l` shows the selected file's log and
`b` shows blame. Every Git
call runs on a worker thread. A project that is not its own repository keeps
the Git tab empty and `mut check` explains why.

Ctrl+N opens an untitled buffer, Ctrl+Tab cycles the open buffers and Ctrl+W
closes the active one. Saves are atomic: μT writes a temporary file beside the
target, flushes it, then renames it. A crash cannot leave a half-written file.
The first save of a path in a session keeps a backup in the cache. Crash
snapshots of modified buffers are written after a short pause, and a recovery
card offers them at the next start. The Editor settings turn auto-save, the
auto-save delay and crash recovery on or off. Closing or quitting with unsaved text opens a card with
Save, Discard and Cancel. The command palette's Switch buffer lists every open
buffer, including untitled ones.

Ctrl+S on an untitled buffer opens a file dialog with a name already filled
in. Ctrl+Shift+S opens it for a saved buffer, and Ctrl+O opens it to load a
file. The dialog lists directories first, hides dotfiles, uses Tab to complete
a name and asks before overwriting an existing file.

The Files tab also opens images. PNG, JPEG, GIF, WebP, BMP and TIFF are decoded
and shown in the editor pane through the Kitty graphics protocol. While an
image is on screen the inspector keeps focus, so Esc and `Ctrl+1` do not drop
you into a text editor; open any text file to return to editing. Opening a card
or the command palette hides the image until it closes. Resizing the
inspector removes the page from the screen immediately, then waits half a
second after the last Shift+Left or Shift+Right before rendering it again. The
image is never retransmitted during a resize, only re-placed.

GIFs animate at their own frame delays. Images scale in both directions to fit
the editor pane, so a small screenshot and a large one both use the space.

Esc in the editor opens Settings. About is a centred identity card: `μT` is
typeset by the embedded engine in the active accent, inside a rounded square
with a transparent background, then an empty line, the version, "Made with <3
by Faris AlFarhan" with the heart in pastel pink, the licence, and a
bottom-centred copyright. All four theme accents are typeset in the background
at startup. Tab switches section, Up and Down pick a field, and Left and Right
change it. The description under the fields explains the selected setting.
Editor handles tab width, scrolloff, the completion popup, the inline ghost
text, auto-save, its delay and crash recovery, Build handles automatic builds and the delay, Appearance cycles frost, ember, paper and monochrome
live, and Keys lists every command; Enter then a chord fully reassigns it, so
the old key stops working. Press `g` on About to open the GitHub page.
Ctrl+Alt+R opens a confirmation card before
clearing every override. Every change is written to
`$XDG_CONFIG_HOME/mut/config.toml`, never to a project file, so nothing needs
committing. The command palette's `License` opens the licence, `Alt+L`
opens it directly, and `f` expands the full terms. The keybinding card is the
original left-aligned list, generated from the registry.

The `testdata/paper` document is a good fixture, including Arabic and wide
characters in `testdata/arabic`.

Build output and logs are ignored by git. The TUI log is at
`$XDG_CACHE_HOME/mut/mut.log`.

## Projects

`mutproject.toml` declares the entrypoints:

```toml
schema = 1

[project]
entrypoints = ["main.tex"]
default = "main.tex"

[build]
shell_escape = false
engine = "pdflatex"         # pdflatex or xelatex
```

`engine = "xelatex"` switches the embedded engine for projects that need
`fontspec` or Arabic. XeLaTeX uses Shelf's font index, so those projects need no
system fonts or TeX installation. `shell_escape = true` lets `\write18` run commands from the document, through
child processes. Minted needs it, and the tools it calls must be on `PATH`.
It is opt in per project.

The root holds `.gitignore`, `.editorconfig`, `README.md`, `mutproject.toml`,
the declared entrypoints, and the content directories `sections/`, `figures/`,
`data/`, `bib/`, `sty/`, `scripts/` alongside generated `build/`. Section
files carry an order prefix, `01-introduction.tex`. Paths are root-relative:
`\input{sections/01-introduction}`, `\includegraphics{figures/plot}`,
`\bibliography{bib/refs}`. No `./`, no `../`, no `\graphicspath`.

Figures written in TeX are written inline in a section file. PhiTeX rebuilds
the paper in milliseconds, so there is no separate figure build.

`mut check` prints `path:line: severity: rule: message` for every violation and exits 1
on an error. The editor shows the same issues in Problems, and Enter opens the
file. `mut init --no-git` scaffolds without version control.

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
auto_save = true             # save after a pause
auto_save_ms = 1500
recovery = true              # crash snapshots in the cache

[build]
auto = true                 # rebuild after a pause
delay_ms = 250

[keys]
# Any command id can gain a key. Defaults stay bound.
# "ctrl+k" = "file.save"
```

Bindings are resolved from the command registry, so every action in the
editor has a stable id. A command named in `[keys]` is fully reassigned: its
default chords are dropped and the configured chord replaces them. A binding
that names an unknown command, or a chord that cannot be parsed, is reported
in the log instead of failing silently.

## Design

- The editor owns the left of the screen. The inspector owns the right and can
  be toggled off, showing the preview, log, files, outline or git.
- Every action is a command with a name, a category and a default key. The
  palette, the help card and the hint footer are generated from that table.
- The engine runs in process, so a keystroke can reach a rendered equation in
  milliseconds.
- A failed build keeps the last good render visible with an error border. The
  cursor never jumps on its own.

## Build and run

```bash
cargo build --release
./target/release/mut
```

During development:

```bash
cargo run --
cargo test
```

## Release packages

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
  algorithm itself, and without that option Kitty reverses Arabic a second
  time through HarfBuzz.
- Rust 1.90 or newer to build.
- No TeX installation. The first build of a document fetches its packages from
  Shelf and caches them; later builds work offline.

`git` is optional for editing, building and previewing. `mut check` and
`mut init` use it when it is present.

## Logs

The TUI cannot write to stderr, so diagnostics go to
`$XDG_CACHE_HOME/mut/mut.log`. Set `MUT_LOG=debug` for more detail.

## Try it

`testdata/paper` is a small paper made for testing: structure, math, a figure,
a table, cross references and a bibliography. `testdata/paper/broken.tex` fails
on purpose. `testdata/arabic/arabic.tex` is a XeLaTeX fixture for the bidi work.

```bash
./target/release/mut testdata/paper/paper.tex
```

## Licence

AGPL-3.0-only. The embedded engine, PhiTeX, is also AGPL-3.0-only. See
`LICENSE` and `NOTICE`.
