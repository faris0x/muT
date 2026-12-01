# Benchmarks

Numbers from the development machine, release profile, 720 line LaTeX
document built from `testdata/paper` plus repeated sections.

| Path | Time |
|---|---|
| syntect, full document | 20.8 ms |
| syntect, 50 line window from a checkpoint | 1.27 ms |
| syntect, 50 line window with a fresh state | 1.27 ms |
| μT scanner, full document | 0.20 ms |

The syntect figures use `SyntaxSet::load_defaults_newlines`, which loads a
precompiled dump, so set loading is excluded. Checkpoint states come from
`HighlightLines::state` and `HighlightLines::from_state`.

A debug build was used for an earlier measurement of 13.6 ms for 34 lines,
which is not comparable and has been discarded.

The scanner wins on the full document by two orders of magnitude. syntect
becomes viable when only the visible window is highlighted, at about 1.3 ms
per keystroke, which is inside the frame budget but more than the entire
document costs with the scanner.

## Bidi and wrap

Release profile, 2000 mixed Arabic and Latin lines at 80 columns:

| Path | Time |
|---|---|
| logical wrap build for the whole document | 2.4 ms |
| bidi for the first 50 visible rows | 0.6 ms |
| eager wrap plus bidi for every row (before lazy bidi) | 23.5 ms |

Bidi rows are computed on first use and cached until the next wrap rebuild, so
an edit pays the 2.4 ms wrap and only the visible rows.
