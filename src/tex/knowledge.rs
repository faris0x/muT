// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! The LaTeX knowledge base.
//!
//! `resources/latex-knowledge.tsv` is generated from the TeX Live kernel,
//! the standard classes and a broad set of packages by
//! `scripts/latex_knowledge.py`. It carries names and argument counts, which
//! are facts; the descriptions live here so they stay short and curated.
//! Packages a project loads are scanned again at run time, so a document can
//! complete commands that are not in this file.

use std::sync::OnceLock;

const BASELINE: &str = include_str!("../../resources/latex-knowledge.tsv");
const PACKAGES: &str = include_str!("../../resources/latex-packages.txt");
const BIB_STYLES: &str = include_str!("../../resources/latex-bst.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Command,
    Environment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub name: String,
    pub kind: Kind,
    /// Required braced arguments.
    pub mandatory: u8,
    /// Optional bracketed arguments.
    pub optional: u8,
    /// The package or class the definition came from.
    pub package: String,
}

impl Definition {
    pub fn arguments(&self) -> u8 {
        self.mandatory + self.optional
    }

    /// The source and signature, for the popup's detail line.
    pub fn detail(&self) -> String {
        let args = match (self.mandatory, self.optional) {
            (0, 0) => String::new(),
            (mandatory, 0) => format!("{mandatory} arg{}", plural(mandatory)),
            (0, optional) => format!("{optional} optional arg{}", plural(optional)),
            (mandatory, optional) => {
                format!("{mandatory} arg{}, {optional} optional", plural(mandatory))
            }
        };
        if args.is_empty() {
            self.package.clone()
        } else {
            format!("{} · {args}", self.package)
        }
    }
}

fn plural(count: u8) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

struct Curated {
    mandatory: u8,
    optional: u8,
    description: &'static str,
}

/// A short description and an exact signature for the commands people reach
/// for most. Parsing `\section` out of `article.cls` cannot recover its one
/// argument, because the class hands it to `\@startsection`.
#[allow(clippy::too_many_lines)]
fn curated(name: &str) -> Option<Curated> {
    let (mandatory, optional, description) = match name {
        // Structure and text.
        "part" => (1, 1, "document part"),
        "chapter" => (1, 1, "chapter heading"),
        "section" => (1, 1, "section heading"),
        "subsection" => (1, 1, "subsection heading"),
        "subsubsection" => (1, 1, "subsubsection heading"),
        "paragraph" => (1, 1, "run-in paragraph heading"),
        "subparagraph" => (1, 1, "run-in subparagraph heading"),
        "title" => (1, 0, "document title"),
        "author" => (1, 0, "document author"),
        "date" => (1, 0, "document date"),
        "maketitle" => (0, 0, "typeset the title block"),
        "tableofcontents" => (0, 0, "table of contents"),
        "listoffigures" => (0, 0, "list of figures"),
        "listoftables" => (0, 0, "list of tables"),
        "appendix" => (0, 0, "switch to appendix numbering"),
        "item" => (0, 1, "list item"),
        "caption" => (1, 1, "float caption"),
        "footnote" => (1, 1, "footnote"),
        "marginpar" => (1, 1, "margin note"),
        "label" => (1, 0, "named reference target"),
        "ref" => (1, 0, "reference a label"),
        "eqref" => (1, 0, "parenthesised equation reference"),
        "pageref" => (1, 0, "page of a label"),
        "autoref" => (1, 0, "reference with its type"),
        "cref" => (1, 0, "clever reference"),
        "Cref" => (1, 0, "capitalised clever reference"),
        "cite" => (1, 1, "citation"),
        "citep" => (2, 0, "parenthetical citation"),
        "citet" => (2, 0, "textual citation"),
        "parencite" => (1, 1, "parenthetical biblatex citation"),
        "textcite" => (1, 1, "textual biblatex citation"),
        "footcite" => (1, 1, "citation in a footnote"),
        "autocite" => (1, 1, "context-sensitive biblatex citation"),
        "nocite" => (1, 0, "add to the bibliography without citing"),
        "bibitem" => (1, 1, "manual bibliography entry"),
        "bibliography" => (1, 0, "bibliography database"),
        "bibliographystyle" => (1, 0, "bibliography style"),
        "addbibresource" => (1, 1, "biblatex database"),
        "printbibliography" => (0, 1, "print the biblatex bibliography"),
        "newcommand" => (2, 1, "define a command"),
        "renewcommand" => (2, 1, "redefine a command"),
        "providecommand" => (2, 1, "define a command if absent"),
        "newenvironment" => (2, 2, "define an environment"),
        "renewenvironment" => (2, 2, "redefine an environment"),
        "DeclareMathOperator" => (2, 0, "declare a math operator"),
        "input" => (1, 0, "include a file"),
        "include" => (1, 0, "include a file on a new page"),
        "includeonly" => (1, 0, "restrict \\include to these files"),
        "usepackage" => (1, 1, "load a package"),
        "RequirePackage" => (1, 1, "load a package from a package"),
        "documentclass" => (1, 1, "set the document class"),
        "begin" => (1, 0, "open an environment"),
        "end" => (1, 0, "close an environment"),

        // Text formatting.
        "textbf" => (1, 0, "bold text"),
        "textit" => (1, 0, "italic text"),
        "textsl" => (1, 0, "slanted text"),
        "textsc" => (1, 0, "small capitals"),
        "texttt" => (1, 0, "monospaced text"),
        "textrm" => (1, 0, "roman family"),
        "textsf" => (1, 0, "sans-serif family"),
        "textup" => (1, 0, "upright shape"),
        "emph" => (1, 0, "emphasis"),
        "underline" => (1, 0, "underline"),
        "textnormal" => (1, 0, "document font"),
        "text" => (1, 0, "text inside math"),
        "mbox" => (1, 0, "unbreakable box"),
        "makebox" => (1, 2, "box with an optional size"),
        "fbox" => (1, 0, "framed box"),
        "parbox" => (2, 1, "paragraph box"),
        "raisebox" => (2, 2, "raised or lowered box"),
        "scalebox" => (2, 1, "scaled box"),
        "resizebox" => (3, 0, "resized box"),
        "rotatebox" => (2, 1, "rotated box"),
        "textcolor" => (2, 1, "coloured text"),
        "colorbox" => (2, 1, "coloured background"),
        "fcolorbox" => (3, 1, "framed colour box"),
        "color" => (1, 1, "switch colour"),
        "href" => (2, 0, "hyperlink"),
        "url" => (1, 0, "URL"),
        "hyperref" => (1, 1, "named hyperlink"),
        "hypersetup" => (1, 0, "hyperref options"),
        "includegraphics" => (1, 1, "include an image"),
        "graphicspath" => (1, 0, "image search paths"),
        "hspace" => (1, 0, "horizontal space"),
        "vspace" => (1, 0, "vertical space"),
        "hfill" => (0, 0, "stretchable horizontal space"),
        "vfill" => (0, 0, "stretchable vertical space"),
        "smallskip" => (0, 0, "small vertical space"),
        "medskip" => (0, 0, "medium vertical space"),
        "bigskip" => (0, 0, "large vertical space"),
        "newline" => (0, 0, "line break"),
        "linebreak" => (0, 1, "line break with strength"),
        "pagebreak" => (0, 1, "page break with strength"),
        "clearpage" => (0, 0, "flush floats and break the page"),
        "newpage" => (0, 0, "start a new page"),
        "noindent" => (0, 0, "suppress indentation"),
        "indent" => (0, 0, "force indentation"),
        "centering" => (0, 0, "centre the following material"),
        "raggedright" => (0, 0, "flush-left paragraphs"),
        "raggedleft" => (0, 0, "flush-right paragraphs"),
        "par" => (0, 0, "end the paragraph"),
        "quad" => (0, 0, "one em of space"),
        "qquad" => (0, 0, "two ems of space"),

        // Math symbols.
        "infty" => (0, 0, "infinity"),
        "nabla" => (0, 0, "nabla"),
        "partial" => (0, 0, "partial derivative"),
        "forall" => (0, 0, "for all"),
        "exists" => (0, 0, "there exists"),
        "nexists" => (0, 0, "there does not exist"),
        "emptyset" | "varnothing" => (0, 0, "empty set"),
        "pm" => (0, 0, "plus or minus"),
        "mp" => (0, 0, "minus or plus"),
        "times" => (0, 0, "multiplication"),
        "cdot" => (0, 0, "centred dot"),
        "leq" => (0, 0, "less than or equal"),
        "geq" => (0, 0, "greater than or equal"),
        "neq" => (0, 0, "not equal"),
        "approx" => (0, 0, "approximately"),
        "equiv" => (0, 0, "equivalent"),
        "sim" => (0, 0, "similar"),
        "propto" => (0, 0, "proportional to"),
        "to" | "rightarrow" => (0, 0, "right arrow"),
        "leftarrow" => (0, 0, "left arrow"),
        "Rightarrow" => (0, 0, "double right arrow"),
        "Leftarrow" => (0, 0, "double left arrow"),
        "leftrightarrow" => (0, 0, "both arrows"),
        "Leftrightarrow" => (0, 0, "double both arrows"),
        "in" => (0, 0, "element of"),
        "notin" => (0, 0, "not an element of"),
        "subset" => (0, 0, "subset"),
        "subseteq" => (0, 0, "subset or equal"),
        "supset" => (0, 0, "superset"),
        "cup" => (0, 0, "union"),
        "cap" => (0, 0, "intersection"),
        "wedge" => (0, 0, "logical and"),
        "vee" => (0, 0, "logical or"),
        "neg" => (0, 0, "negation"),
        "sin" => (0, 0, "sine"),
        "cos" => (0, 0, "cosine"),
        "tan" => (0, 0, "tangent"),
        "log" => (0, 0, "logarithm"),
        "ln" => (0, 0, "natural logarithm"),
        "exp" => (0, 0, "exponential"),
        "max" => (0, 0, "maximum"),
        "min" => (0, 0, "minimum"),
        "sup" => (0, 0, "supremum"),
        "inf" => (0, 0, "infimum"),
        "det" => (0, 0, "determinant"),
        "gcd" => (0, 0, "greatest common divisor"),

        // Math.
        "frac" => (2, 0, "fraction"),
        "dfrac" => (2, 0, "display-style fraction"),
        "tfrac" => (2, 0, "text-style fraction"),
        "binom" => (2, 0, "binomial coefficient"),
        "sqrt" => (1, 1, "square or nth root"),
        "sum" => (0, 0, "summation"),
        "prod" => (0, 0, "product"),
        "int" => (0, 0, "integral"),
        "oint" => (0, 0, "contour integral"),
        "lim" => (0, 0, "limit"),
        "mathbb" => (1, 0, "blackboard bold"),
        "mathcal" => (1, 0, "calligraphic"),
        "mathbf" => (1, 0, "bold math"),
        "mathrm" => (1, 0, "roman math"),
        "mathit" => (1, 0, "italic math"),
        "mathsf" => (1, 0, "sans-serif math"),
        "mathtt" => (1, 0, "monospaced math"),
        "mathnormal" => (1, 0, "math italics"),
        "boldsymbol" => (1, 0, "bold symbol"),
        "operatorname" => (1, 0, "named operator"),
        "overset" => (2, 0, "symbol above"),
        "underset" => (2, 0, "symbol below"),
        "underbrace" => (1, 0, "underbrace"),
        "overbrace" => (1, 0, "overbrace"),
        "overline" => (1, 0, "overline"),
        "hat" => (1, 0, "hat accent"),
        "widehat" => (1, 0, "wide hat accent"),
        "bar" => (1, 0, "bar accent"),
        "vec" => (1, 0, "vector arrow"),
        "dot" => (1, 0, "dot accent"),
        "ddot" => (1, 0, "double dot accent"),
        "tilde" => (1, 0, "tilde accent"),
        "widetilde" => (1, 0, "wide tilde accent"),
        "left" => (1, 0, "open a delimiter"),
        "right" => (1, 0, "close a delimiter"),
        "big" | "Big" | "bigg" | "Bigg" => (1, 0, "larger delimiter"),
        "tag" => (1, 0, "equation tag"),
        "notag" | "nonumber" => (0, 0, "suppress the equation number"),
        "intertext" => (1, 0, "text between aligned lines"),
        "SI" | "qty" => (2, 1, "quantity with a unit"),
        "si" => (1, 1, "unit"),
        "num" => (1, 1, "formatted number"),

        // Environments that take an argument.
        "minipage" => (1, 1, "boxed page fragment"),
        "tabular" => (1, 1, "tabular material"),
        "array" => (1, 1, "math array"),
        "figure" | "figure*" => (0, 1, "figure float"),
        "table" | "table*" => (0, 1, "table float"),
        "theorem" | "lemma" | "proposition" | "corollary" | "definition" | "remark" | "example" => {
            (0, 1, "theorem-like environment")
        }
        "proof" => (0, 1, "proof environment"),

        // Tables.
        "toprule" => (0, 1, "top rule"),
        "midrule" => (0, 1, "middle rule"),
        "bottomrule" => (0, 1, "bottom rule"),
        "hline" => (0, 0, "horizontal rule"),
        "cline" => (1, 0, "partial horizontal rule"),
        "multicolumn" => (3, 0, "spanning table cell"),
        "multirow" => (3, 0, "spanning table rows"),
        "cmidrule" => (1, 1, "partial rule with trimming"),
        "addlinespace" => (0, 1, "extra space between rows"),
        "newcolumntype" => (2, 1, "define a column type"),

        // Drawing and listing.
        "draw" => (1, 0, "TikZ path"),
        "node" => (1, 2, "TikZ node"),
        "fill" => (1, 0, "TikZ fill"),
        "clip" => (1, 0, "TikZ clip"),
        "usetikzlibrary" => (1, 0, "load a TikZ library"),
        "lstinputlisting" => (1, 1, "typeset a source file"),
        "lstset" => (1, 0, "configure listings"),
        "inputminted" => (2, 1, "typeset a file with minted"),
        "mintinline" => (2, 0, "inline minted code"),

        // Theorems and page furniture.
        "newtheorem" => (2, 1, "declare a theorem environment"),
        "theoremstyle" => (1, 0, "theorem style"),
        "pagestyle" => (1, 0, "page style"),
        "thispagestyle" => (1, 0, "page style for this page"),
        "pagenumbering" => (1, 0, "page number style"),
        "setcounter" => (2, 0, "set a counter"),
        "addtocounter" => (2, 0, "change a counter"),
        "stepcounter" => (1, 0, "advance a counter"),
        "refstepcounter" => (1, 0, "advance a counter and make it referenceable"),
        "value" => (1, 0, "counter value"),
        "setlength" => (2, 0, "set a length"),
        "addtolength" => (2, 0, "change a length"),
        "settowidth" => (2, 0, "set a length to a box's width"),
        "linespread" => (1, 0, "line spacing factor"),
        "setstretch" => (1, 0, "line stretch"),
        "onehalfspacing" => (0, 0, "one and a half spacing"),
        "doublespacing" => (0, 0, "double spacing"),
        "singlespacing" => (0, 0, "single spacing"),
        "setlist" => (1, 1, "enumitem list settings"),
        "DeclareGraphicsExtensions" => (1, 0, "image extensions in search order"),
        "hyphenation" => (1, 0, "hyphenation exceptions"),
        "selectlanguage" => (1, 0, "switch language"),
        "foreignlanguage" => (2, 0, "text in another language"),
        "setmainfont" => (1, 1, "main font"),
        "setsansfont" => (1, 1, "sans font"),
        "setmonofont" => (1, 1, "monospaced font"),
        "newfontfamily" => (2, 1, "named font family"),
        "setmathfont" => (1, 1, "math font"),
        _ => return None,
    };
    Some(Curated {
        mandatory,
        optional,
        description,
    })
}

/// Whether the optional argument is common enough to insert as `[]`.
/// Most LaTeX optional arguments are better left out of the template.
pub fn optional_template(name: &str) -> bool {
    matches!(
        name,
        "sqrt" | "makebox" | "parbox" | "raisebox" | "scalebox" | "resizebox"
    )
}

/// How common a command is in ordinary LaTeX. Used to rank the popup
/// before project usage and context are applied.
pub fn popularity(name: &str) -> u32 {
    match name {
        "section" | "frac" | "textbf" | "cite" | "ref" | "label" | "item" | "begin" | "end"
        | "includegraphics" | "sum" | "int" | "alpha" | "beta" | "gamma" | "infty" | "partial"
        | "times" | "cdot" | "leq" | "geq" | "neq" => 100,
        "subsection" | "emph" | "sqrt" | "left" | "right" | "hat" | "vec" | "dot" | "mathbb"
        | "mathrm" | "text" | "caption" | "usepackage" | "documentclass" | "newcommand"
        | "itemize" | "enumerate" | "figure" | "table" | "input" | "include" | "bibliography"
        | "binom" | "dfrac" | "tfrac" | "operatorname" | "forall" | "exists" | "rightarrow"
        | "to" | "in" | "subset" | "cup" | "cap" | "prod" | "lim" | "inf" | "sup" | "max"
        | "min" | "log" | "ln" | "exp" | "sin" | "cos" | "tan" | "det" | "cdots" | "ldots" => 90,
        "subsubsection" | "paragraph" | "chapter" | "part" | "title" | "author" | "date"
        | "maketitle" | "tableofcontents" | "footnote" | "url" | "href" | "textcolor"
        | "colorbox" | "fbox" | "parbox" | "vspace" | "hspace" | "centering" | "newline"
        | "clearpage" | "newpage" | "noindent" | "quad" | "qquad" | "underline" | "textsc"
        | "texttt" | "textrm" | "textsf" | "mathbf" | "mathcal" | "mathit" | "mathsf"
        | "mathtt" | "overline" | "underbrace" | "overbrace" | "widehat" | "widetilde" | "tag"
        | "notag" | "nonumber" | "intertext" | "nabla" | "emptyset" | "pm" | "mp" | "approx"
        | "equiv" | "sim" | "propto" | "leftarrow" | "Rightarrow" | "Leftarrow"
        | "leftrightarrow" | "Leftrightarrow" | "notin" | "subseteq" | "supset" | "wedge"
        | "vee" | "neg" | "gcd" | "oint" | "iint" | "iiint" | "bigcup" | "bigcap" | "coprod"
        | "limsup" | "liminf" => 70,
        "renewcommand"
        | "providecommand"
        | "newenvironment"
        | "renewenvironment"
        | "DeclareMathOperator"
        | "graphicspath"
        | "lstinputlisting"
        | "addbibresource"
        | "bibliographystyle"
        | "printbibliography"
        | "parencite"
        | "textcite"
        | "autocite"
        | "footcite"
        | "cref"
        | "Cref"
        | "autoref"
        | "pageref"
        | "eqref"
        | "nameref"
        | "vref"
        | "cline"
        | "multicolumn"
        | "multirow"
        | "toprule"
        | "midrule"
        | "bottomrule"
        | "hline"
        | "newtheorem"
        | "theoremstyle"
        | "setlength"
        | "setcounter"
        | "addtocounter"
        | "value"
        | "linespread"
        | "setstretch"
        | "onehalfspacing"
        | "doublespacing"
        | "singlespacing"
        | "setlist"
        | "usetikzlibrary"
        | "draw"
        | "node"
        | "fill"
        | "clip"
        | "path" => 50,
        _ => 0,
    }
}
/// Whether a command belongs in math. Package membership supplies most of
/// the signal; this covers the kernel commands that do not say so.
#[allow(clippy::too_many_lines)]
pub fn is_math(name: &str) -> bool {
    matches!(
        name,
        "frac"
            | "dfrac"
            | "tfrac"
            | "binom"
            | "sqrt"
            | "sum"
            | "prod"
            | "coprod"
            | "int"
            | "iint"
            | "iiint"
            | "oint"
            | "lim"
            | "limsup"
            | "liminf"
            | "sup"
            | "inf"
            | "max"
            | "min"
            | "det"
            | "gcd"
            | "Pr"
            | "log"
            | "ln"
            | "exp"
            | "sin"
            | "cos"
            | "tan"
            | "left"
            | "right"
            | "big"
            | "Big"
            | "bigg"
            | "Bigg"
            | "mathbb"
            | "mathcal"
            | "mathbf"
            | "mathrm"
            | "mathit"
            | "mathsf"
            | "mathtt"
            | "operatorname"
            | "overset"
            | "underset"
            | "overbrace"
            | "underbrace"
            | "overline"
            | "underline"
            | "hat"
            | "widehat"
            | "bar"
            | "vec"
            | "dot"
            | "ddot"
            | "tilde"
            | "widetilde"
            | "text"
            | "tag"
            | "notag"
            | "nonumber"
            | "intertext"
            | "infty"
            | "nabla"
            | "partial"
            | "forall"
            | "exists"
            | "nexists"
            | "emptyset"
            | "varnothing"
            | "pm"
            | "mp"
            | "times"
            | "cdot"
            | "leq"
            | "geq"
            | "neq"
            | "approx"
            | "equiv"
            | "sim"
            | "propto"
            | "to"
            | "rightarrow"
            | "leftarrow"
            | "Rightarrow"
            | "Leftarrow"
            | "leftrightarrow"
            | "Leftrightarrow"
            | "in"
            | "notin"
            | "subset"
            | "subseteq"
            | "supset"
            | "cup"
            | "cap"
            | "wedge"
            | "vee"
            | "neg"
            | "cdots"
            | "ldots"
            | "quad"
            | "qquad"
    )
}

/// Scripts a big operator normally carries: `(lower, upper)`.
pub fn scripts(name: &str) -> Option<(bool, bool)> {
    match name {
        "sum" | "prod" | "coprod" | "bigcup" | "bigcap" | "bigvee" | "bigwedge" | "bigoplus"
        | "bigotimes" | "int" | "iint" | "iiint" | "oint" => Some((true, true)),
        "lim" | "limsup" | "liminf" | "sup" | "inf" | "max" | "min" | "det" | "gcd" => {
            Some((true, false))
        }
        _ => None,
    }
}

/// A one-line description, else an empty string.
pub fn describe(name: &str) -> &'static str {
    curated(name).map_or("", |entry| entry.description)
}

fn baseline() -> &'static Vec<Definition> {
    static BASELINE_DEFS: OnceLock<Vec<Definition>> = OnceLock::new();
    BASELINE_DEFS.get_or_init(|| {
        let mut definitions = Vec::with_capacity(4300);
        for line in BASELINE.lines() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(kind), Some(name), Some(mandatory), Some(optional), Some(package)) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                continue;
            };
            let Some(kind) = (match kind {
                "c" => Some(Kind::Command),
                "e" => Some(Kind::Environment),
                _ => None,
            }) else {
                continue;
            };
            let with_curated = |definition: &mut Definition| {
                if let Some(entry) = curated(name) {
                    definition.mandatory = entry.mandatory;
                    definition.optional = entry.optional;
                }
            };
            let mut definition = Definition {
                name: name.to_string(),
                kind,
                mandatory: mandatory.parse().unwrap_or(0),
                optional: optional.parse().unwrap_or(0),
                package: package.to_string(),
            };
            with_curated(&mut definition);
            definitions.push(definition);
        }
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions.dedup_by(|left, right| left.name == right.name && left.kind == right.kind);
        definitions
    })
}

/// The embedded kernel, class and package index.
pub fn definitions() -> &'static [Definition] {
    baseline()
}

pub fn commands() -> impl Iterator<Item = &'static Definition> {
    definitions()
        .iter()
        .filter(|definition| definition.kind == Kind::Command)
}

pub fn environments() -> impl Iterator<Item = &'static Definition> {
    definitions()
        .iter()
        .filter(|definition| definition.kind == Kind::Environment)
}

/// Every `.sty` and `.cls` name the reference distribution knows.
pub fn package_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        PACKAGES
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    })
}

/// Every bibliography style the reference distribution knows.
pub fn bib_styles() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        BIB_STYLES
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    })
}

/// Parse the definition commands in a TeX source file.
///
/// This is deliberately a scanner, not a TeX interpreter. It recognises the
/// user-level forms (`\newcommand`, `\NewDocumentCommand`, `\newenvironment`
/// and friends), skips names containing `@`, and takes the argument count
/// from the form. A few package definitions will be missed; the popup shows
/// the source package so the result stays honest.
#[allow(clippy::too_many_lines)]
pub fn scan_definitions(text: &str, package: &str) -> Vec<Definition> {
    let plain = strip_comments(text);
    let bytes = plain.as_bytes();
    let mut definitions: Vec<Definition> = Vec::new();
    let mut seen: Vec<(Kind, String)> = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let Some((word, after)) = control_word(&plain, i) else {
            i += 1;
            continue;
        };
        i = after;
        match word.as_str() {
            "newcommand" | "renewcommand" | "providecommand" | "DeclareRobustCommand" => {
                let Some((name, after)) = command_name(&plain, i) else {
                    continue;
                };
                i = after;
                let (mandatory, optional) = bracket_signature(&plain, i);
                push_unique(
                    &mut definitions,
                    &mut seen,
                    Definition {
                        name,
                        kind: Kind::Command,
                        mandatory,
                        optional,
                        package: package.to_string(),
                    },
                );
            }
            "NewDocumentCommand"
            | "RenewDocumentCommand"
            | "ProvideDocumentCommand"
            | "DeclareDocumentCommand" => {
                let Some((name, after)) = command_name(&plain, i) else {
                    continue;
                };
                let (mandatory, optional) =
                    group_at(&plain, after).map_or((0, 0), |(spec, _)| xparse_signature(&spec));
                push_unique(
                    &mut definitions,
                    &mut seen,
                    Definition {
                        name,
                        kind: Kind::Command,
                        mandatory,
                        optional,
                        package: package.to_string(),
                    },
                );
            }
            "DeclareMathSymbol"
            | "DeclareMathDelimiter"
            | "DeclareMathAccent"
            | "DeclareMathRadical" => {
                if let Some((name, _)) = command_name(&plain, i) {
                    push_unique(
                        &mut definitions,
                        &mut seen,
                        Definition {
                            name,
                            kind: Kind::Command,
                            mandatory: 0,
                            optional: 0,
                            package: package.to_string(),
                        },
                    );
                }
            }
            "def" | "gdef" | "edef" | "xdef" => {
                if let Some((name, after)) = command_name(&plain, i) {
                    push_unique(
                        &mut definitions,
                        &mut seen,
                        Definition {
                            name,
                            kind: Kind::Command,
                            mandatory: def_arity(&plain, after),
                            optional: 0,
                            package: package.to_string(),
                        },
                    );
                }
            }
            "DeclareMathOperator" => {
                let mut after = skip_space(&plain, i);
                if bytes.get(after) == Some(&b'*') {
                    after = skip_space(&plain, after + 1);
                }
                if let Some((name, _)) = command_name(&plain, after) {
                    push_unique(
                        &mut definitions,
                        &mut seen,
                        Definition {
                            name,
                            kind: Kind::Command,
                            mandatory: 0,
                            optional: 0,
                            package: package.to_string(),
                        },
                    );
                }
            }
            "newenvironment" | "renewenvironment" => {
                let Some((name, after)) = group_at(&plain, i) else {
                    continue;
                };
                let name = name.trim().to_string();
                let (mandatory, optional) = bracket_signature(&plain, after);
                let name = name.strip_prefix('\\').unwrap_or(&name).to_string();
                if name.is_empty() || name.contains('@') {
                    continue;
                }
                push_unique(
                    &mut definitions,
                    &mut seen,
                    Definition {
                        name,
                        kind: Kind::Environment,
                        mandatory,
                        optional,
                        package: package.to_string(),
                    },
                );
            }
            "NewDocumentEnvironment"
            | "RenewDocumentEnvironment"
            | "DeclareDocumentEnvironment" => {
                let Some((name, after)) = group_at(&plain, i) else {
                    continue;
                };
                let (mandatory, optional) =
                    group_at(&plain, after).map_or((0, 0), |(spec, _)| xparse_signature(&spec));
                let name = name.trim().replace('\\', "");
                if name.is_empty() || name.contains('@') {
                    continue;
                }
                push_unique(
                    &mut definitions,
                    &mut seen,
                    Definition {
                        name,
                        kind: Kind::Environment,
                        mandatory,
                        optional,
                        package: package.to_string(),
                    },
                );
            }
            _ => {}
        }
    }
    definitions
}

fn push_unique(
    definitions: &mut Vec<Definition>,
    seen: &mut Vec<(Kind, String)>,
    definition: Definition,
) {
    if definition.name.is_empty()
        || definition.name.contains('@')
        || !definition
            .name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '*' || ch == '-' || ch == '_')
    {
        return;
    }
    let key = (definition.kind, definition.name.clone());
    if seen.contains(&key) {
        return;
    }
    seen.push(key);
    definitions.push(definition);
}

fn control_word(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'@') {
        i += 1;
    }
    (i > start + 1).then(|| (text[start + 1..i].to_string(), i))
}

fn skip_space(text: &str, mut i: usize) -> usize {
    let bytes = text.as_bytes();
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    i
}

fn command_name(text: &str, i: usize) -> Option<(String, usize)> {
    let i = skip_space(text, i);
    let bytes = text.as_bytes();
    if bytes.get(i) == Some(&b'{') {
        let (inner, after) = group_at(text, i)?;
        let name = inner
            .trim()
            .strip_prefix('\\')
            .unwrap_or(inner.trim())
            .to_string();
        (!name.is_empty()).then_some((name, after))
    } else if bytes.get(i) == Some(&b'\\') {
        control_word(text, i)
    } else {
        None
    }
}

/// Read `{...}`, `[...]` or `<...>` at `start`.
fn group_at(text: &str, start: usize) -> Option<(String, usize)> {
    let i = skip_space(text, start);
    let bytes = text.as_bytes();
    let open = *bytes.get(i)?;
    let close = match open {
        b'{' => Some(b'}'),
        b'[' => Some(b']'),
        b'<' => Some(b'>'),
        _ => None,
    }?;
    let mut depth = 0usize;
    let mut j = i;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => {
                j += 2;
                continue;
            }
            byte if byte == open => depth += 1,
            byte if byte == close => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[i + 1..j].to_string(), j + 1));
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

/// `\newcommand{\x}[2][default]`: two mandatory arguments, the first
/// optional because it has a default.
fn bracket_signature(text: &str, start: usize) -> (u8, u8) {
    let i = skip_space(text, start);
    let Some((count, after)) = group_at(text, i).filter(|_| text.as_bytes().get(i) == Some(&b'['))
    else {
        return (0, 0);
    };
    let total = count.trim().parse::<u8>().unwrap_or(0);
    let after = skip_space(text, after);
    let optional = u8::from(text.as_bytes().get(after) == Some(&b'['));
    (total.saturating_sub(optional), optional)
}

/// Count arguments in an xparse argument specification.
fn xparse_signature(spec: &str) -> (u8, u8) {
    let mut mandatory = 0u8;
    let mut optional = 0u8;
    let bytes = spec.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'm' | b'b' | b'e' | b'E' => {
                mandatory += 1;
                if matches!(bytes[i], b'e' | b'E') {
                    if let Some((_, after)) = group_at(spec, i + 1) {
                        i = after;
                        continue;
                    }
                }
            }
            b'o' | b'O' | b'v' | b's' | b'd' | b'D' | b'r' | b'R' | b't' | b'g' | b'G' => {
                optional += 1;
                if matches!(bytes[i], b'O' | b'G') {
                    if let Some((_, after)) = group_at(spec, i + 1) {
                        i = after;
                        continue;
                    }
                } else if matches!(bytes[i], b'd' | b'D' | b'r' | b'R') {
                    if let Some((_, after)) = group_at(spec, i + 1) {
                        i = after;
                        if bytes[i - 1] == b'>' && bytes.get(i) == Some(&b'{') {
                            if let Some((_, after)) = group_at(spec, i) {
                                i = after;
                                continue;
                            }
                        }
                        continue;
                    }
                }
            }
            b'>' => {
                if let Some((_, after)) = group_at(spec, i + 1) {
                    i = after;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (mandatory, optional)
}

/// Count `#1`..`#9` in a `\def` parameter text before its replacement.
fn def_arity(text: &str, start: usize) -> u8 {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut digits = [false; 10];
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'{' => break,
            b'#' if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() => {
                digits[usize::from(bytes[i + 1] - b'0')] = true;
                i += 2;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    u8::try_from(digits.iter().skip(1).filter(|set| **set).count()).unwrap_or(9)
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut slashes = 0usize;
    let mut in_comment = false;
    for ch in text.chars() {
        if ch == '\n' {
            in_comment = false;
            out.push(ch);
            slashes = 0;
            continue;
        }
        if in_comment {
            continue;
        }
        if ch == '%' && slashes.is_multiple_of(2) {
            in_comment = true;
            continue;
        }
        if ch == '\\' {
            slashes += 1;
        } else {
            slashes = 0;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_carries_the_kernel() {
        let names: Vec<&str> = commands()
            .map(|definition| definition.name.as_str())
            .collect();
        assert!(names.contains(&"frac"));
        assert!(names.contains(&"section"));
        assert!(names.contains(&"includegraphics"));
        assert!(names.contains(&"infty"));
        let section = commands().find(|entry| entry.name == "section").unwrap();
        assert_eq!((section.mandatory, section.optional), (1, 1));
    }

    #[test]
    fn environments_are_separate() {
        assert!(environments().any(|entry| entry.name == "figure"));
        assert!(environments().any(|entry| entry.name == "figure*"));
    }

    #[test]
    fn scans_newcommand_signatures() {
        let text = "\\newcommand{\\vect}[2][x]{#1 #2}\n\\newcommand\\foo{bar}\n";
        let defs = scan_definitions(text, "project");
        assert_eq!(defs.len(), 2);
        assert_eq!((defs[0].mandatory, defs[0].optional), (1, 1));
        assert_eq!(defs[1].name, "foo");
    }

    #[test]
    fn scans_xparse_signatures() {
        let text = "\\NewDocumentCommand{\\pair}{O{} m}{#1 #2}\n";
        let defs = scan_definitions(text, "project");
        assert_eq!((defs[0].mandatory, defs[0].optional), (1, 1));
    }

    #[test]
    fn read_def_parameter_counts() {
        let text = "\\def\\pair#1#2{#1#2}\n\\gdef\\none{x}\n";
        let defs = scan_definitions(text, "project");
        assert_eq!(defs[0].mandatory, 2);
        assert_eq!(defs[1].mandatory, 0);
    }

    #[test]
    fn scans_math_symbol_declarations() {
        let text = "\\DeclareMathSymbol{\\infty}{\\mathord}{symbols}{\"31}\n";
        let defs = scan_definitions(text, "project");
        assert!(defs.iter().any(|entry| entry.name == "infty"));
    }

    #[test]
    fn scans_environments() {
        let text = "\\newenvironment{proofbox}[1][Note]{\\begin{quote}}{\\end{quote}}\n";
        let defs = scan_definitions(text, "project");
        assert_eq!(defs[0].kind, Kind::Environment);
        assert_eq!(defs[0].name, "proofbox");
    }

    #[test]
    fn skips_internal_names_and_comments() {
        let text = "% \\newcommand{\\hidden}{x}\n\\newcommand{\\@internal}{y}\n";
        assert!(scan_definitions(text, "project").is_empty());
    }

    #[test]
    fn ignores_escaped_percent() {
        let text = "50\\% \\newcommand{\\kept}{x}\n";
        assert_eq!(scan_definitions(text, "project").len(), 1);
    }
}
