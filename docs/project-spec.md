# μT project specification

Schema 1. This is the normative layout for a μT project, enforced by
`mut check` and reported in the editor's Problems tab.

## Root and Git

- The project root is the directory containing `mutproject.toml`.
- The project root must equal the Git root. μT never treats a parent
  repository as the project.
- A paper inside a larger repository is valid only when the paper directory
  has its own `.git` directory or file.
- Git is optional for editing, building and preview. `mut check` requires it.
- μT never embeds Git; it runs the `git` executable.

## Manifest

`mutproject.toml` is required:

```toml
schema = 1

[project]
entrypoints = ["main.tex"]
default = "main.tex"

[build]
shell_escape = false
engine = "pdflatex"
```

- `schema` is the integer `1`. Unknown keys are errors.
- `entrypoints` is a non-empty list of unique root `.tex` file names.
- Every entrypoint exists, matches the file naming rule and contains
  `\documentclass`.
- `default` is one of the entrypoints.
- Only entrypoints may contain `\documentclass`.
- No other `.tex` file may sit in the root.
- `[build].shell_escape` defaults to `false`. Setting it to `true` lets
  `\write18` run commands from the document, which `minted` needs. Those
  commands run as child processes and their tools must be on `PATH`.
- `[build].engine` is `pdflatex` by default or `xelatex`. XeLaTeX is needed
  for `fontspec`, system fonts and Arabic typesetting. With the Shelf file
  source it uses the release font index. The `texlive` file source does not
  yet provide XeLaTeX fonts; use Shelf for XeLaTeX projects.

## Layout

```
.git/  .github/  .gitattributes  .gitignore  .editorconfig
README.md  LICENSE  mutproject.toml
main.tex  other declared entrypoints
sections/  figures/  data/  bib/  sty/  scripts/  build/
```

- No other top-level entry. `README.md`, `.gitignore` and `.editorconfig` are
  required. `LICENSE`, `.github/` and `.gitattributes` are optional.
- No `Makefile`, `Justfile`, `justfile` or `latexmkrc` anywhere.
- `sections/` holds only `.tex`; the order prefix is required,
  `01-introduction.tex`.
- `figures/` holds only `.pdf .png .jpg .jpeg .svg .eps`.
- `data/` holds only `.csv .tsv .dat .json`, every file tracked.
- `bib/` holds only `.bib`.
- `sty/` holds only `.sty .cls .bst`.
- `scripts/` holds helper files, with no Makefile or Justfile.
- `build/` is generated, ignored and not scanned.
- Symlinks are forbidden below the root.
- Directory depth is at most 3 below the root:
  `sections/part/chapter/file.tex` is allowed.

Files and directories below the root are lowercase with hyphens:
`^[a-z0-9]([a-z0-9-]*[a-z0-9])?$`, with one extension on files.
`README.md`, `LICENSE`, `.gitignore`, `.gitattributes`, `.editorconfig` and
`mutproject.toml` are literal exemptions.

## Paths

All paths in TeX commands are relative to the project root.

- Absolute paths, `./` and `../` are errors.
- Computed paths are errors: an argument containing `\ # { } * ?` or any
  character outside the path rule fails.
- Paths are always braced. `\input foo` is an error.
- Extensionless paths resolve by exact name, then the natural extension. For
  images the order is `.pdf .png .jpg .jpeg .svg .eps`.
- `\graphicspath`, `\import` and `\subimport` are errors.
- Every referenced file exists and is tracked by Git, except files under
  `build/`, which are exempt.
- Every non-root `.tex` file is reachable from at least one entrypoint.
  Orphans and include cycles are errors.

Covered commands:

| Command | Target |
|---|---|
| `\input` | `.tex` under `sections/`, or generated under `build/` |
| `\include`, `\subfile` | `.tex` under `sections/` |
| `\includegraphics` | image under `figures/` |
| `\includesvg` | `.svg` under `figures/` |
| `\bibliography`, `\addbibresource` | `.bib` under `bib/` |
| `\bibliographystyle` | `.bst` under `sty/` |
| `\lstinputlisting`, `\verbatiminput`, `\inputminted` argument | `data/` or `scripts/` |
| `\usepackage`, `\documentclass` with a slash | `sty/` |

Bare package names such as `amsmath` are distribution packages and are not
checked against `sty/`.

Comments, the `comment` environment, `verbatim`, `verbatim*`, `lstlisting` and
`minted` blocks are ignored.

## Figures

Figures written in TeX are written inline in `sections/*.tex`, inside a
`figure` environment or as plain TikZ. The embedded engine rebuilds the whole
paper in milliseconds, so there is no standalone figure workflow and no second
build root. Imported artwork goes under `figures/`. A `figures/plot.tex` with
`\documentclass{standalone}` is an error.

`standalone`, `subfiles` and `\tikzexternalize` are not supported.

## Generated files

Must not be tracked:

```
build/**  *.aux  *.log  *.out  *.toc  *.lof  *.lot
*.bbl  *.blg  *.bcf  *.run.xml  *.fdb_latexmk  *.fls  *.synctex.gz
*.nav  *.snm  *.vrb  root *.pdf  *~  .*.swp  .DS_Store  Thumbs.db
```

The root `.gitignore` must ignore these. Coverage is tested with
`git check-ignore --no-index -q`.

## Commands

- `mut check [path]`: strict. Requires the manifest, Git, and a repository
  rooted at the project. Exit 0 with no errors, 1 with errors, 2 for usage.
- `mut build [entrypoint]`: builds the default or a named entrypoint and
  writes `build/<stem>.pdf`. Needs neither Git nor a passing check.
- `mut init [path] [--no-git] [--name NAME] [--email EMAIL]`: scaffold the
  files, run `git init -b main`, and commit `Initial project`. Never
  overwrites. Missing identity prompts on a TTY and otherwise fails.
- `mut [path]`: open the editor at a path, or at the current directory.

## Without Git

Editing, building, preview and SyncTeX work. The editor shows a dismissible
setup card once per session:

- `NoRepository`: create the repository or continue.
- `ParentRepository`: explains the nested repository rule.
- `Missing`: explains that only `mut check` needs Git.

Project issues appear in Problems with their file and line; Enter opens the
issue. Structure issues never block a build.

## Git in the editor

When the project root is the Git root, the status line shows the branch and
ahead/behind counts, the Files tree and the gutter show change markers, and
the Git tab lists changes, stages, unstages and commits. All of it runs on a
worker thread. A project that sits inside a parent repository keeps the Git
tab empty, since μT does not treat the parent as the project.
