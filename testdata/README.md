# Test fixtures

These documents exist so μT has realistic material to open, build and break
while it is being developed.

## paper/

A short paper with a table of contents, included sections, mathematics, a
theorem, a TikZ figure, a booktabs table, cross references and a bibliography.

Build it with:

```bash
cd paper
latexmk -pdf paper.tex
```

`broken.tex` fails on purpose. It contains an undefined command so the Problems
and Log panes always have something to show.

`refs.bib` holds the two entries the paper cites.

## arabic/

`arabic.tex` uses fontspec and XeTeX's built-in RTL primitives. The directory
is a μT project with `engine = "xelatex"` and Amiri, which comes from Shelf, so
no TeX installation is needed.

```bash
cd arabic
mut build
```

It exists for the XeLaTeX engine tests and the editor's bidi work.

Build output is ignored by git.
