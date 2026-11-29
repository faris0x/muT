# muT

A terminal LaTeX studio. One process, no external TeX installation, no second
PDF viewer.

muT is being rewritten for version 2. The `v2` branch is the work in progress.
The released 1.x editor lives on `v1-archive` and in the `v1.1.0` tag.

## Status

Phase 0 of the rewrite: repository foundation, terminal lifecycle, logging,
signal handling and the command registry. The editor, inspector and the
embedded typesetting engine arrive in later phases. The design is driven by a
written plan kept with the project notes.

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
