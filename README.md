# muT

A terminal LaTeX studio. One process, no external TeX installation, no second
PDF viewer.

muT is being rewritten for version 2. The `v2` branch is the work in progress.
The released 1.x editor lives on `v1-archive` and in the `v1.1.0` tag.

## Status

Phase 2 of the rewrite: the UI shell. The editor sits in a frame with the
version on the border, LaTeX is coloured from the active theme, and a command
palette and generated keybinding card sit on a dimmed backdrop. Three themes
ship, the keymap is configurable, and every movement is a named command. The
inspector, preview and embedded engine arrive in phases 3 and 4.

## Keys

| Key | Action |
|---|---|
| `Ctrl+S` | Save |
| `Ctrl+Q` | Quit |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+A` | Select all |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste |
| `Ctrl+F` | Find |
| `Ctrl+R` | Replace all |
| `Ctrl+P` | Command palette |
| `F1` / `Ctrl+H` | Keybindings |
| Arrows, `Home`, `End`, `PgUp`, `PgDn` | Move |
| `Shift` with movement | Extend selection |
| `Enter` | New line, keeping the indentation |
| `Tab` | Four spaces |
| `Esc` | Clear the selection or close a prompt |

The editor opens any UTF-8 file. The `testdata/paper` document is a good
fixture, including Arabic and wide characters in `testdata/arabic`.

Build output and logs are ignored by git. The TUI log is at
`$XDG_CACHE_HOME/muT/muT.log`.

## Configuration

`$XDG_CONFIG_HOME/muT/config.toml` is created on first run.

```toml
[theme]
name = "frost"              # frost, ember or paper

[editor]
tab_width = 4
scrolloff = 4

[keys]
# Any command id can gain a key. Defaults stay bound.
# "ctrl+k" = "file.save"
```

Bindings are resolved from the command registry, so every action in the
editor has a stable id. A binding that names an unknown command, or a chord
that cannot be parsed, is reported in the log instead of failing silently.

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
./target/release/muT
```

During development:

```bash
cargo run --
cargo test
```

## Requirements

- A terminal with the Kitty graphics protocol. Kitty is the supported terminal.
- Rust 1.90 or newer to build.
- No TeX installation is required at runtime once the embedded engine lands.

`git` is optional and only used by the git integration.

## Logs

The TUI cannot write to stderr, so diagnostics go to
`$XDG_CACHE_HOME/muT/muT.log`. Set `MUT_LOG=debug` for more detail.

## Try it

`testdata/paper` is a small paper made for testing: structure, math, a figure,
a table, cross references and a bibliography. `testdata/paper/broken.tex` fails
on purpose. `testdata/arabic/arabic.tex` is a XeLaTeX fixture for the bidi work.

```bash
pdflatex -output-directory=/tmp/mut-demo testdata/paper/paper.tex
```

## Licence

AGPL-3.0-only. The embedded engine, PhiTeX, is also AGPL-3.0-only. See
`LICENSE` and `NOTICE`.
