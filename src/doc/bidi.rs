// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Bidi ordering and Arabic shaping for one wrapped row.
//!
//! The editor stores logical text. This module turns a logical row into
//! visually ordered glyphs: Arabic letters become their contextual
//! presentation forms, and the Unicode bidi algorithm orders the runs. Each
//! glyph keeps its logical range, so the cursor, selection and clicks can map
//! between the two orders.

use unicode_bidi::{bidi_class, BidiClass, BidiInfo, Level};

use crate::doc::text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone)]
pub struct Glyph {
    /// First logical character of the glyph, in the line.
    pub logical_start: usize,
    /// One past the last logical character.
    pub logical_end: usize,
    pub text: String,
    pub width: usize,
    /// Visual cell where the glyph starts.
    pub cell: usize,
    pub rtl: bool,
}

#[derive(Debug, Clone, Default)]
pub struct VisualRow {
    pub glyphs: Vec<Glyph>,
    pub width: usize,
    /// The paragraph direction the row was laid out with.
    pub rtl_base: bool,
}

impl VisualRow {
    pub fn text(&self) -> String {
        let mut text = String::new();
        for glyph in &self.glyphs {
            text.push_str(&glyph.text);
        }
        text
    }
}

/// Shape and reorder a single line for ordinary UI text. The editor uses the
/// same glyphs, but without a cursor map.
pub fn display_text(text: &str) -> String {
    let end = text.chars().count();
    visual_row(text, 0, end, base_direction(text), 1).text()
}

/// The paragraph direction with which a logical line is laid out.
pub fn base_direction(text: &str) -> Direction {
    for ch in text.chars() {
        match bidi_class(ch) {
            BidiClass::L => return Direction::Ltr,
            BidiClass::R | BidiClass::AL => return Direction::Rtl,
            _ => {}
        }
    }
    Direction::Ltr
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joining {
    Dual,
    Right,
    None,
}

/// Build the visual row for the logical range `start..end` of `line`, in
/// character offsets. `tab_width` expands tabs at their column.
pub fn visual_row(
    line: &str,
    start: usize,
    end: usize,
    base: Direction,
    tab_width: usize,
) -> VisualRow {
    let clusters = text::graphemes(line);
    let mut atoms: Vec<Atom> = Vec::new();
    let mut column = 0;

    for cluster in clusters
        .into_iter()
        .filter(|cluster| cluster.start >= start && cluster.end <= end)
    {
        let raw = text::slice_chars(line, cluster.start, cluster.end);
        let clean: String = raw
            .chars()
            .filter(|ch| !matches!(ch, '\u{200C}' | '\u{200D}'))
            .collect();
        let break_after = raw.contains('\u{200C}');
        if clean.is_empty() {
            if break_after {
                atoms.push(Atom::barrier(cluster.start, cluster.end));
            }
            // A lone zero-width joiner is transparent.
            continue;
        }
        if cluster.tab {
            let tab = tab_width.max(1);
            let cells = tab - (column % tab);
            atoms.push(Atom {
                logical_start: cluster.start,
                logical_end: cluster.end,
                text: " ".repeat(cells),
                width: cells,
                base: None,
                marks: String::new(),
                byte_start: 0,
                join_prev: false,
                join_next: false,
                break_after: false,
            });
            column += cells;
            continue;
        }

        let base_char = clean.chars().next().unwrap_or(' ');
        let marks: String = clean.chars().skip(1).collect();
        let arabic = is_arabic(base_char);
        atoms.push(Atom {
            logical_start: cluster.start,
            logical_end: cluster.end,
            text: clean,
            width: cluster.width,
            base: arabic.then_some(base_char),
            marks,
            byte_start: 0,
            join_prev: false,
            join_next: false,
            break_after,
        });
        column += cluster.width;
    }

    let has_rtl = line
        .chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .any(|ch| matches!(bidi_class(ch), BidiClass::R | BidiClass::AL));

    shape(&mut atoms);
    if has_rtl {
        order(atoms, base)
    } else {
        logical_row(&atoms)
    }
}

struct Atom {
    logical_start: usize,
    logical_end: usize,
    text: String,
    width: usize,
    base: Option<char>,
    marks: String,
    byte_start: usize,
    join_prev: bool,
    join_next: bool,
    break_after: bool,
}

impl Atom {
    fn barrier(start: usize, end: usize) -> Self {
        Self {
            logical_start: start,
            logical_end: end,
            text: String::new(),
            width: 0,
            base: None,
            marks: String::new(),
            byte_start: 0,
            join_prev: false,
            join_next: false,
            break_after: true,
        }
    }
}

fn shape(atoms: &mut Vec<Atom>) {
    for index in 0..atoms.len() {
        let Some(base) = atoms[index].base else {
            continue;
        };
        let previous = index.checked_sub(1).and_then(|i| {
            if atoms[i].break_after {
                None
            } else {
                atoms[i].base
            }
        });
        let next = if atoms[index].break_after {
            None
        } else {
            atoms.get(index + 1).and_then(|atom| atom.base)
        };
        let current = joining(base);
        let join_previous =
            current != Joining::None && previous.is_some_and(|ch| joining(ch) == Joining::Dual);
        let join_next =
            current == Joining::Dual && next.is_some_and(|ch| joining(ch) != Joining::None);
        atoms[index].join_prev = join_previous;
        atoms[index].join_next = join_next;

        if let Some((isolated, final_form, initial, medial)) = forms(base) {
            let shaped = match (join_previous, join_next) {
                (true, true) => medial.or(initial).unwrap_or(final_form),
                (true, false) => final_form,
                (false, true) => initial.unwrap_or(isolated),
                (false, false) => isolated,
            };
            atoms[index].text = format!("{shaped}{}", atoms[index].marks);
        }
    }

    // Lam followed by an alef becomes a single ligature glyph. The forms of
    // the surrounding letters were computed above and do not change.
    let mut index = 0;
    while index + 1 < atoms.len() {
        if atoms[index].base == Some('\u{0644}') && atoms[index].join_next {
            if let Some(ligature) = atoms[index + 1].base.and_then(lam_alef) {
                let shaped = if atoms[index].join_prev {
                    ligature.1
                } else {
                    ligature.0
                };
                let marks = format!("{}{}", atoms[index].marks, atoms[index + 1].marks);
                atoms[index].text = format!("{shaped}{marks}");
                atoms[index].logical_end = atoms[index + 1].logical_end;
                atoms[index].width = 1;
                atoms[index].join_next = false;
                atoms.remove(index + 1);
            }
        }
        index += 1;
    }
}

fn order(mut atoms: Vec<Atom>, base: Direction) -> VisualRow {
    let mut shaped = String::new();
    for atom in &mut atoms {
        atom.byte_start = shaped.len();
        shaped.push_str(&atom.text);
    }
    if shaped.is_empty() {
        return VisualRow::default();
    }

    let level = match base {
        Direction::Ltr => Level::ltr(),
        Direction::Rtl => Level::rtl(),
    };
    let info = BidiInfo::new(&shaped, Some(level));
    let Some(paragraph) = info.paragraphs.first() else {
        return logical_row(&atoms);
    };
    let (levels, runs) = info.visual_runs(paragraph, 0..shaped.len());

    let mut used = vec![false; atoms.len()];
    let mut glyphs = Vec::with_capacity(atoms.len());
    for run in runs {
        let mut group: Vec<usize> = atoms
            .iter()
            .enumerate()
            .filter(|(index, atom)| {
                !used[*index]
                    && !atom.text.is_empty()
                    && atom.byte_start >= run.start
                    && atom.byte_start < run.end
            })
            .map(|(index, _)| index)
            .collect();
        let rtl = levels
            .get(run.start)
            .is_some_and(unicode_bidi::Level::is_rtl);
        if rtl {
            group.reverse();
        }
        for index in group {
            used[index] = true;
            push_glyph(&mut glyphs, &atoms[index], rtl);
        }
    }
    // Anything the runs missed, for safety, in logical order.
    for (index, atom) in atoms.iter().enumerate() {
        if !used[index] && !atom.text.is_empty() {
            push_glyph(&mut glyphs, atom, false);
        }
    }
    VisualRow {
        width: glyphs.last().map_or(0, |glyph| glyph.cell + glyph.width),
        glyphs,
        rtl_base: base == Direction::Rtl,
    }
}

fn logical_row(atoms: &[Atom]) -> VisualRow {
    let mut glyphs = Vec::new();
    for atom in atoms {
        if !atom.text.is_empty() {
            push_glyph(&mut glyphs, atom, false);
        }
    }
    VisualRow {
        width: glyphs.last().map_or(0, |glyph| glyph.cell + glyph.width),
        glyphs,
        rtl_base: false,
    }
}

fn push_glyph(glyphs: &mut Vec<Glyph>, atom: &Atom, rtl: bool) {
    let cell = glyphs
        .last()
        .map_or(0, |glyph: &Glyph| glyph.cell + glyph.width);
    glyphs.push(Glyph {
        logical_start: atom.logical_start,
        logical_end: atom.logical_end,
        text: atom.text.clone(),
        width: atom.width,
        cell,
        rtl,
    });
}

/// Where the caret sits, in cells, for a logical character position.
pub fn caret_cell(row: &VisualRow, logical: usize) -> usize {
    let Some(first) = row
        .glyphs
        .iter()
        .find(|glyph| glyph.logical_start <= logical && logical < glyph.logical_end)
    else {
        // At the end of the row, follow the last logical glyph.
        let Some(last) = row.glyphs.iter().max_by_key(|glyph| glyph.logical_end) else {
            return 0;
        };
        return if last.rtl {
            last.cell
        } else {
            last.cell + last.width
        };
    };
    if logical == first.logical_start {
        if first.rtl {
            first.cell + first.width
        } else {
            first.cell
        }
    } else if first.rtl {
        first.cell
    } else {
        first.cell + first.width
    }
}

/// The logical position nearest a visual cell.
pub fn logical_at(row: &VisualRow, visual: usize) -> usize {
    let Some(glyph) = row
        .glyphs
        .iter()
        .find(|glyph| visual >= glyph.cell && visual < glyph.cell + glyph.width)
    else {
        return row
            .glyphs
            .iter()
            .max_by_key(|glyph| glyph.logical_end)
            .map_or(0, |glyph| glyph.logical_end);
    };
    let offset = visual - glyph.cell;
    if offset == 0 {
        return if glyph.rtl {
            glyph.logical_end
        } else {
            glyph.logical_start
        };
    }
    if offset + 1 >= glyph.width {
        return if glyph.rtl {
            glyph.logical_start
        } else {
            glyph.logical_end
        };
    }
    if glyph.rtl {
        glyph.logical_start
    } else {
        glyph.logical_end
    }
}

fn is_arabic(ch: char) -> bool {
    matches!(ch, '\u{0621}'..='\u{064A}' | '\u{066E}'..='\u{06D3}')
}

fn joining(ch: char) -> Joining {
    match ch {
        '\u{0621}' => Joining::None,
        '\u{0622}'..='\u{0625}'
        | '\u{0627}'
        | '\u{0629}'
        | '\u{062F}'..='\u{0632}'
        | '\u{0648}'
        | '\u{0649}' => Joining::Right,
        ch if is_arabic(ch) => Joining::Dual,
        _ => Joining::None,
    }
}

/// Isolated, final, initial and medial forms.
fn forms(ch: char) -> Option<(char, char, Option<char>, Option<char>)> {
    let forms = match ch {
        '\u{0621}' => ('\u{FE80}', '\u{FE80}', None, None),
        '\u{0622}' => ('\u{FE81}', '\u{FE82}', None, None),
        '\u{0623}' => ('\u{FE83}', '\u{FE84}', None, None),
        '\u{0624}' => ('\u{FE85}', '\u{FE86}', None, None),
        '\u{0625}' => ('\u{FE87}', '\u{FE88}', None, None),
        '\u{0626}' => ('\u{FE89}', '\u{FE8A}', Some('\u{FE8B}'), Some('\u{FE8C}')),
        '\u{0627}' => ('\u{FE8D}', '\u{FE8E}', None, None),
        '\u{0628}' => ('\u{FE8F}', '\u{FE90}', Some('\u{FE91}'), Some('\u{FE92}')),
        '\u{0629}' => ('\u{FE93}', '\u{FE94}', None, None),
        '\u{062A}' => ('\u{FE95}', '\u{FE96}', Some('\u{FE97}'), Some('\u{FE98}')),
        '\u{062B}' => ('\u{FE99}', '\u{FE9A}', Some('\u{FE9B}'), Some('\u{FE9C}')),
        '\u{062C}' => ('\u{FE9D}', '\u{FE9E}', Some('\u{FE9F}'), Some('\u{FEA0}')),
        '\u{062D}' => ('\u{FEA1}', '\u{FEA2}', Some('\u{FEA3}'), Some('\u{FEA4}')),
        '\u{062E}' => ('\u{FEA5}', '\u{FEA6}', Some('\u{FEA7}'), Some('\u{FEA8}')),
        '\u{062F}' => ('\u{FEA9}', '\u{FEAA}', None, None),
        '\u{0630}' => ('\u{FEAB}', '\u{FEAC}', None, None),
        '\u{0631}' => ('\u{FEAD}', '\u{FEAE}', None, None),
        '\u{0632}' => ('\u{FEAF}', '\u{FEB0}', None, None),
        '\u{0633}' => ('\u{FEB1}', '\u{FEB2}', Some('\u{FEB3}'), Some('\u{FEB4}')),
        '\u{0634}' => ('\u{FEB5}', '\u{FEB6}', Some('\u{FEB7}'), Some('\u{FEB8}')),
        '\u{0635}' => ('\u{FEB9}', '\u{FEBA}', Some('\u{FEBB}'), Some('\u{FEBC}')),
        '\u{0636}' => ('\u{FEBD}', '\u{FEBE}', Some('\u{FEBF}'), Some('\u{FEC0}')),
        '\u{0637}' => ('\u{FEC1}', '\u{FEC2}', Some('\u{FEC3}'), Some('\u{FEC4}')),
        '\u{0638}' => ('\u{FEC5}', '\u{FEC6}', Some('\u{FEC7}'), Some('\u{FEC8}')),
        '\u{0639}' => ('\u{FEC9}', '\u{FECA}', Some('\u{FECB}'), Some('\u{FECC}')),
        '\u{063A}' => ('\u{FECD}', '\u{FECE}', Some('\u{FECF}'), Some('\u{FED0}')),
        '\u{0641}' => ('\u{FED1}', '\u{FED2}', Some('\u{FED3}'), Some('\u{FED4}')),
        '\u{0642}' => ('\u{FED5}', '\u{FED6}', Some('\u{FED7}'), Some('\u{FED8}')),
        '\u{0643}' => ('\u{FED9}', '\u{FEDA}', Some('\u{FEDB}'), Some('\u{FEDC}')),
        '\u{0644}' => ('\u{FEDD}', '\u{FEDE}', Some('\u{FEDF}'), Some('\u{FEE0}')),
        '\u{0645}' => ('\u{FEE1}', '\u{FEE2}', Some('\u{FEE3}'), Some('\u{FEE4}')),
        '\u{0646}' => ('\u{FEE5}', '\u{FEE6}', Some('\u{FEE7}'), Some('\u{FEE8}')),
        '\u{0647}' => ('\u{FEE9}', '\u{FEEA}', Some('\u{FEEB}'), Some('\u{FEEC}')),
        '\u{0648}' => ('\u{FEED}', '\u{FEEE}', None, None),
        '\u{0649}' => ('\u{FEEF}', '\u{FEF0}', None, None),
        '\u{064A}' => ('\u{FEF1}', '\u{FEF2}', Some('\u{FEF3}'), Some('\u{FEF4}')),
        _ => return None,
    };
    Some(forms)
}

/// Isolated and final forms of a lam-alef ligature.
fn lam_alef(alef: char) -> Option<(char, char)> {
    match alef {
        '\u{0622}' => Some(('\u{FEF5}', '\u{FEF6}')),
        '\u{0623}' => Some(('\u{FEF7}', '\u{FEF8}')),
        '\u{0625}' => Some(('\u{FEF9}', '\u{FEFA}')),
        '\u{0627}' => Some(('\u{FEFB}', '\u{FEFC}')),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str) -> VisualRow {
        let base = base_direction(text);
        visual_row(text, 0, text.chars().count(), base, 4)
    }

    #[test]
    fn directions_come_from_the_first_strong_character() {
        assert_eq!(base_direction("hello"), Direction::Ltr);
        assert_eq!(base_direction("مرحبا"), Direction::Rtl);
        assert_eq!(base_direction(" 123 مرحبا"), Direction::Rtl);
        assert_eq!(base_direction("123"), Direction::Ltr);
    }

    #[test]
    fn latin_rows_keep_their_order() {
        let visual = row("hello world");
        assert_eq!(visual.text(), "hello world");
        assert_eq!(visual.width, 11);
        let caret = caret_cell(&visual, 5);
        assert_eq!(caret, 5);
        assert_eq!(logical_at(&visual, 5), 5);
    }

    #[test]
    fn arabic_letters_take_contextual_forms() {
        // س ل ا م: seen initial, lam-alef final, meem isolated.
        let visual = row("سلام");
        let text = visual.text();
        assert!(text.contains('\u{FEB3}'), "seen initial: {text:?}");
        assert!(
            text.contains('\u{FEFB}') || text.contains('\u{FEFC}'),
            "lam-alef: {text:?}"
        );
        assert!(text.contains('\u{FEE1}'), "meem isolated: {text:?}");
        assert_eq!(visual.glyphs.len(), 3);
    }

    #[test]
    fn an_rtl_run_is_reversed_in_an_ltr_line() {
        let visual = row("abc مرحبا def");
        let text = visual.text();
        assert!(text.starts_with("abc "));
        assert!(text.ends_with(" def"));
        let arabic: String = visual
            .glyphs
            .iter()
            .filter(|glyph| glyph.rtl)
            .map(|glyph| glyph.text.clone())
            .collect();
        assert!(!arabic.is_empty());
        // The Arabic run's glyphs are in visual order, which is the reverse
        // of their logical order.
        let logical: Vec<usize> = visual
            .glyphs
            .iter()
            .filter(|glyph| glyph.rtl)
            .map(|glyph| glyph.logical_start)
            .collect();
        assert!(logical.windows(2).all(|pair| pair[0] > pair[1]));
    }

    #[test]
    fn caret_and_click_round_trip_in_ltr_text() {
        let visual = row("hello");
        for col in 0..5 {
            let cell = caret_cell(&visual, col);
            assert_eq!(logical_at(&visual, cell), col);
        }
        assert_eq!(caret_cell(&visual, 5), 5);
    }

    #[test]
    fn shaping_keeps_marks_attached() {
        let visual = row("بِسْمِ");
        assert!(visual.glyphs.iter().all(|glyph| glyph.width <= 1));
        assert!(visual
            .text()
            .chars()
            .any(|ch| matches!(ch, '\u{064B}'..='\u{0652}')));
    }

    #[test]
    fn a_lam_alef_is_one_glyph() {
        let visual = row("لا");
        assert_eq!(visual.glyphs.len(), 1);
        assert!(visual.text().contains('\u{FEFB}') || visual.text().contains('\u{FEFC}'));
    }

    #[test]
    fn a_zwnj_breaks_the_lam_alef_ligature() {
        let visual = row("ل\u{200C}ا");
        assert_eq!(visual.glyphs.len(), 2);
        assert!(!visual.text().contains('\u{FEFB}'));
        assert!(!visual.text().contains('\u{FEFC}'));
    }

    #[test]
    fn display_text_shapes_arabic() {
        let out = display_text("سلام");
        assert_ne!(out, "سلام");
        assert!(out.chars().any(|ch| matches!(ch, '\u{fe70}'..='\u{feff}')));
    }

    #[test]
    fn tabs_expand_in_place() {
        let visual = visual_row("a\tb", 0, 3, Direction::Ltr, 4);
        assert_eq!(visual.text(), "a   b");
        assert_eq!(visual.width, 5);
    }
}
