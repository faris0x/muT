#!/usr/bin/env python3
# Copyright (c) 2026 Faris Alfarhan
# SPDX-License-Identifier: AGPL-3.0-only
"""Build resources/latex-knowledge.tsv from a TeX Live installation.

The file records the user-level commands and environments the LaTeX kernel,
the standard classes and a broad set of common packages define. muT embeds
it as the baseline autocomplete index; packages a project loads are scanned
again at run time, so this file only needs to cover the common ground.

Usage: scripts/latex_knowledge.py > resources/latex-knowledge.tsv
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys

FILES = [
    "latex.ltx",
    "fontmath.ltx",
    "article.cls",
    "report.cls",
    "book.cls",
    "letter.cls",
    "beamer.cls",
    "memoir.cls",
    "scrartcl.cls",
    "amsmath.sty",
    "amssymb.sty",
    "amsthm.sty",
    "amsfonts.sty",
    "mathtools.sty",
    "physics.sty",
    "graphicx.sty",
    "graphics.sty",
    "xcolor.sty",
    "color.sty",
    "hyperref.sty",
    "url.sty",
    "geometry.sty",
    "booktabs.sty",
    "tabularx.sty",
    "longtable.sty",
    "array.sty",
    "multirow.sty",
    "makecell.sty",
    "float.sty",
    "caption.sty",
    "subcaption.sty",
    "wrapfig.sty",
    "tikz.sty",
    "pgfplots.sty",
    "biblatex.sty",
    "natbib.sty",
    "enumitem.sty",
    "fancyhdr.sty",
    "titlesec.sty",
    "titletoc.sty",
    "tocloft.sty",
    "listings.sty",
    "minted.sty",
    "fontspec.sty",
    "amssymb.sty",
    "amsfonts.sty",
    "latexsym.sty",
    "mathrsfs.sty",
    "bm.sty",
    "stmaryrd.sty",
    "textcomp.sty",
    "unicode-math.sty",
    "polyglossia.sty",
    "babel.sty",
    "siunitx.sty",
    "microtype.sty",
    "setspace.sty",
    "parskip.sty",
    "cleveref.sty",
    "varioref.sty",
    "tcolorbox.sty",
    "algorithm2e.sty",
    "algorithmicx.sty",
    "algpseudocode.sty",
    "algpseudocode.sty",
    "csquotes.sty",
    "etoolbox.sty",
    "xparse.sty",
    "calc.sty",
    "ifthen.sty",
    "xspace.sty",
    "needspace.sty",
    "ragged2e.sty",
    "soul.sty",
    "ulem.sty",
    "verbatim.sty",
    "fancyvrb.sty",
    "appendix.sty",
    "hhline.sty",
    "colortbl.sty",
    "xltabular.sty",
    "adjustbox.sty",
    "import.sty",
    "subfiles.sty",
    "standalone.sty",
    "pdfpages.sty",
    "fontawesome5.sty",
    "acronym.sty",
    "glossaries.sty",
    "makeidx.sty",
    "imakeidx.sty",
    "epigraph.sty",
    "mdframed.sty",
    "tabularray.sty",
    "nicematrix.sty",
    "chemfig.sty",
    "mhchem.sty",
    "circuitikz.sty",
    "tikz-cd.sty",
    "forest.sty",
    "pstricks.sty",
    "dcolumn.sty",
    "threeparttable.sty",
    "ltablex.sty",
    "supertabular.sty",
    "tabu.sty",
    "ctable.sty",
    "enumitem.sty",
    "tasks.sty",
    "paralist.sty",
    "quoting.sty",
    "marginnote.sty",
    "sidenotes.sty",
    "scrlayer-scrpage.sty",
    "KOMA-Script.sty",
    "titlesec.sty",
    "abstract.sty",
    "authblk.sty",
    "titling.sty",
    "datetime2.sty",
    "isodate.sty",
    "fmtcount.sty",
    "numprint.sty",
    "spreadtab.sty",
    "xlop.sty",
    "tkz-euclide.sty",
    "tkz-tab.sty",
]

DEFINERS = (
    "newcommand",
    "renewcommand",
    "providecommand",
    "DeclareRobustCommand",
)
NEW_DOC = (
    "NewDocumentCommand",
    "RenewDocumentCommand",
    "ProvideDocumentCommand",
    "DeclareDocumentCommand",
)
SYMBOL_DECLS = (
    "DeclareMathSymbol",
    "DeclareMathDelimiter",
    "DeclareMathAccent",
    "DeclareMathRadical",
)
ENVS = ("newenvironment", "renewenvironment")
NEW_DOC_ENVS = (
    "NewDocumentEnvironment",
    "RenewDocumentEnvironment",
    "DeclareDocumentEnvironment",
)
TEX_DEFS = ("def", "gdef", "edef", "xdef")

CONTROL = re.compile(r"\\([A-Za-z]+)")


def strip_comments(text: str) -> str:
    out = []
    for line in text.splitlines():
        i = 0
        kept = []
        while i < len(line):
            ch = line[i]
            if ch == "%":
                slashes = 0
                j = i - 1
                while j >= 0 and line[j] == "\\":
                    slashes += 1
                    j -= 1
                if slashes % 2 == 0:
                    break
            kept.append(ch)
            i += 1
        out.append("".join(kept))
    return "\n".join(out)


def skip_space(text: str, i: int) -> int:
    while i < len(text) and text[i] in " \t\r\n":
        i += 1
    return i


def read_group(text: str, i: int, open_ch: str = "{", close_ch: str = "}") -> tuple[str | None, int]:
    i = skip_space(text, i)
    if i >= len(text) or text[i] != open_ch:
        return None, i
    depth = 0
    start = i + 1
    while i < len(text):
        ch = text[i]
        if ch == "\\":
            i += 2
            continue
        if ch == open_ch:
            depth += 1
        elif ch == close_ch:
            depth -= 1
            if depth == 0:
                return text[start:i], i + 1
        i += 1
    return None, i


def read_command_name(text: str, i: int) -> tuple[str | None, int]:
    i = skip_space(text, i)
    if i < len(text) and text[i] == "{":
        name, i = read_group(text, i)
        if name is None:
            return None, i
        name = name.strip()
        if name.startswith("\\"):
            name = name[1:].strip()
        return (name, i) if name else (None, i)
    if i < len(text) and text[i] == "\\":
        m = CONTROL.match(text, i)
        if m:
            return m.group(1), m.end()
        return text[i + 1 : i + 2], i + 2
    return None, i


def xparse_args(spec: str) -> tuple[int, int]:
    """Return (mandatory, optional) argument counts for an xparse spec."""
    mandatory = 0
    optional = 0
    i = 0
    while i < len(spec):
        ch = spec[i]
        if ch in " \t\r\n":
            i += 1
            continue
        if ch in "m":
            mandatory += 1
            i += 1
        elif ch in "ov":
            optional += 1
            i += 1
        elif ch == "s":
            optional += 1
            i += 1
        elif ch in "OGdt":
            optional += 1
            if ch in "OG":
                _, i = read_group(spec, i + 1)
            elif ch == "d":
                _, i = read_group(spec, i + 1, "<", ">")
            elif ch == "t":
                i += 1
            elif ch == "g":
                i += 1
        elif ch in "eE":
            mandatory += 1
            _, i = read_group(spec, i + 1)
        elif ch == "r":
            optional += 1
            _, i = read_group(spec, i + 1, "<", ">")
        elif ch == "R":
            optional += 1
            _, i = read_group(spec, i + 1, "<", ">")
            _, i = read_group(spec, i)
        elif ch in "+!":
            i += 1
        elif ch == ">":
            _, i = read_group(spec, i + 1)
        else:
            i += 1
    return mandatory, optional


def def_arity(text: str, i: int) -> int:
    """Count #1..#9 in a \\def's parameter text before its replacement."""
    digits: set[int] = set()
    while i < len(text):
        ch = text[i]
        if ch == "\\":
            i += 2
            continue
        if ch == "%":
            while i < len(text) and text[i] != "\n":
                i += 1
            continue
        if ch == "{":
            break
        if ch == "#" and i + 1 < len(text) and text[i + 1].isdigit():
            digits.add(int(text[i + 1]))
            i += 2
            continue
        i += 1
    return min(9, max(digits, default=0))


def scan_file(path: str, package: str) -> list[tuple[str, str, int, int]]:
    try:
        raw = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return []
    text = strip_comments(raw)
    found: list[tuple[str, str, int, int]] = []
    seen: set[tuple[str, str]] = set()

    def add(kind: str, name: str, mandatory: int, optional: int) -> None:
        if not name or "@" in name or not re.match(r"^[A-Za-z][A-Za-z0-9*]*$", name):
            return
        key = (kind, name)
        if key in seen:
            return
        seen.add(key)
        found.append((kind, name, mandatory, optional))

    for m in CONTROL.finditer(text):
        word = m.group(1)
        i = m.end()
        if word in DEFINERS:
            name, i = read_command_name(text, i)
            if name is None:
                continue
            mandatory = 0
            optional = 0
            j = skip_space(text, i)
            if j < len(text) and text[j] == "[":
                count, j = read_group(text, j, "[", "]")
                try:
                    mandatory = int((count or "0").strip())
                except ValueError:
                    mandatory = 0
                k = skip_space(text, j)
                if k < len(text) and text[k] == "[":
                    optional = 1
                    mandatory = max(0, mandatory - 1)
            add("c", name, mandatory, optional)
        elif word in NEW_DOC:
            name, i = read_command_name(text, i)
            if name is None:
                continue
            spec, _ = read_group(text, i)
            if spec is None:
                add("c", name, 0, 0)
                continue
            mandatory, optional = xparse_args(spec)
            add("c", name, mandatory, optional)
        elif word in SYMBOL_DECLS:
            name, _ = read_command_name(text, i)
            if name:
                add("c", name, 0, 0)
        elif word == "DeclareMathOperator":
            i = skip_space(text, i)
            if i < len(text) and text[i] == "*":
                i += 1
            name, _ = read_command_name(text, i)
            if name:
                add("c", name, 0, 0)
        elif word in ENVS:
            name, i = read_group(text, i)
            if name is None:
                continue
            mandatory = 0
            optional = 0
            j = skip_space(text, i)
            if j < len(text) and text[j] == "[":
                count, j = read_group(text, j, "[", "]")
                try:
                    mandatory = int((count or "0").strip())
                except ValueError:
                    mandatory = 0
                k = skip_space(text, j)
                if k < len(text) and text[k] == "[":
                    optional = 1
                    mandatory = max(0, mandatory - 1)
            add("e", name.strip(), mandatory, optional)
        elif word in NEW_DOC_ENVS:
            name, i = read_group(text, i)
            if name is None:
                continue
            spec, _ = read_group(text, i)
            mandatory, optional = xparse_args(spec or "")
            add("e", name.strip(), mandatory, optional)
        elif word in TEX_DEFS:
            i = skip_space(text, i)
            if i < len(text) and text[i] == "\\":
                m2 = CONTROL.match(text, i)
                if m2:
                    add("c", m2.group(1), def_arity(text, m2.end()), 0)
    return found


def main() -> int:
    if shutil.which("kpsewhich") is None:
        print("kpsewhich not found", file=sys.stderr)
        return 1
    rows: dict[tuple[str, str], tuple[str, int, int, str]] = {}
    for name in dict.fromkeys(FILES):
        out = subprocess.run(
            ["kpsewhich", name], capture_output=True, text=True, check=False
        ).stdout.strip()
        if not out:
            continue
        package = name.rsplit(".", 1)[0]
        for kind, command, mandatory, optional in scan_file(out, package):
            key = (kind, command)
            if key not in rows:
                rows[key] = (command, mandatory, optional, package)
    print("# kind\tname\tmandatory\toptional\tpackage")
    for (kind, name), (_, mandatory, optional, package) in sorted(rows.items()):
        print(f"{kind}\t{name}\t{mandatory}\t{optional}\t{package}")
    print(
        f"# {len(rows)} entries from {len(set(FILES))} files",
        file=sys.stderr,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
