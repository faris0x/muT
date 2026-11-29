# Test fixtures

These documents exist so muT has realistic material to open, build and break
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

`arabic.tex` uses fontspec and XeTeX's built-in RTL primitives, so it needs
XeLaTeX and an Arabic font. It avoids the bidi package so it builds on a
minimal TeX Live. It exists for the bidi and shaping work in phase 9.

```bash
cd arabic
xelatex arabic.tex
```

Build output is ignored by git.
