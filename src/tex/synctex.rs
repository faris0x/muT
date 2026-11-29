// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! A small SyncTeX reader: forward lookup from a source line to page
//! rectangles, and inverse lookup from a page point to a source line.
//!
//! The format is the text one written by TeX. Coordinates are in scaled
//! points and are converted to PDF points here.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// One scaled point in PDF points: 65536 sp/pt times 72.27/72.
const SP: f32 = 65_781.76;

/// A rectangle on a page, in PDF points from the top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageRect {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
struct Record {
    page: usize,
    file: PathBuf,
    line: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Debug, Default)]
pub struct SyncTex {
    records: Vec<Record>,
}

impl SyncTex {
    /// Read a `.synctex` or `.synctex.gz` file.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        if bytes.starts_with(&[0x1f, 0x8b]) {
            let mut text = String::new();
            // PhiTeX flushes several gzip members, so the multi-member reader
            // is required; the single-member one stops after the header.
            flate2::read::MultiGzDecoder::new(bytes.as_slice())
                .read_to_string(&mut text)
                .map_err(|error| error.to_string())?;
            Ok(Self::parse(
                &text,
                path.parent().unwrap_or_else(|| Path::new(".")),
            ))
        } else {
            let text = String::from_utf8_lossy(&bytes);
            Ok(Self::parse(
                &text,
                path.parent().unwrap_or_else(|| Path::new(".")),
            ))
        }
    }

    fn parse(text: &str, root: &Path) -> Self {
        let mut files: HashMap<u32, PathBuf> = HashMap::new();
        let mut records = Vec::new();
        let mut page = 0usize;
        let mut unit = 1.0f32;

        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Input:") {
                if let Some((tag, path)) = rest.split_once(':') {
                    if let Ok(tag) = tag.parse::<u32>() {
                        let path = PathBuf::from(path);
                        files.insert(
                            tag,
                            if path.is_absolute() {
                                path
                            } else {
                                root.join(path)
                            },
                        );
                    }
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("Unit:") {
                unit = rest.trim().parse().unwrap_or(1.0);
                continue;
            }
            if let Some(rest) = line.strip_prefix('{') {
                page = rest.trim().parse::<usize>().unwrap_or(1).saturating_sub(1);
                continue;
            }
            if let Some(record) = parse_record(line, &files, unit, page) {
                records.push(record);
            }
        }

        Self { records }
    }

    /// The rectangles for `line` in `file`, one per page that has content
    /// there. Lines near the target are used when the exact line has no box.
    pub fn forward(&self, file: &Path, line: usize) -> Vec<PageRect> {
        for distance in 0..=3usize {
            let mut rects = self.forward_exact(file, line.saturating_sub(distance));
            if distance > 0 {
                rects.extend(self.forward_exact(file, line + distance));
            }
            if !rects.is_empty() {
                return rects;
            }
        }
        Vec::new()
    }

    fn forward_exact(&self, file: &Path, line: usize) -> Vec<PageRect> {
        let mut pages: HashMap<usize, PageRect> = HashMap::new();
        for record in self
            .records
            .iter()
            .filter(|record| record.line == line && same_file(&record.file, file))
        {
            let entry = pages.entry(record.page).or_insert(PageRect {
                page: record.page,
                x: record.x,
                y: record.y,
                width: record.width.max(2.0),
                height: record.height.max(2.0),
            });
            let right = (record.x + record.width).max(entry.x + entry.width);
            let bottom = (record.y + record.height).max(entry.y + entry.height);
            entry.x = entry.x.min(record.x);
            entry.y = entry.y.min(record.y);
            entry.width = right - entry.x;
            entry.height = bottom - entry.y;
        }
        let mut rects: Vec<PageRect> = pages.into_values().collect();
        rects.sort_by_key(|rect| rect.page);
        rects
    }

    /// The source line nearest to `(x, y)` on `page`. `x` and `y` are PDF
    /// points from the top-left corner.
    pub fn inverse(&self, page: usize, x: f32, y: f32) -> Option<(PathBuf, usize)> {
        let mut best: Option<(&Record, f32)> = None;
        for record in self.records.iter().filter(|record| record.page == page) {
            let left = record.x;
            let top = record.y;
            let right = record.x + record.width.max(2.0);
            let bottom = record.y + record.height.max(2.0);
            let dx = if x < left {
                left - x
            } else if x > right {
                x - right
            } else {
                0.0
            };
            let dy = if y < top {
                top - y
            } else if y > bottom {
                y - bottom
            } else {
                0.0
            };
            // Prefer a record that carries a box over a bare point.
            let box_bonus = if record.width > 0.0 { 0.0 } else { 3.0 };
            let distance = dx * dx + dy * dy + box_bonus;
            if best.is_none_or(|(_, current)| distance < current) {
                best = Some((record, distance));
            }
        }
        best.map(|(record, _)| (record.file.clone(), record.line))
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

fn parse_record(
    line: &str,
    files: &HashMap<u32, PathBuf>,
    unit: f32,
    page: usize,
) -> Option<Record> {
    let kind = line.chars().next()?;
    // Boxes `[` are paragraphs and would cover the whole body. The hboxes and
    // points are the per-line detail the preview highlights.
    if !matches!(kind, '(' | 'h' | 'v' | 'x' | 'k' | '$') {
        return None;
    }
    let (head, rest) = line[1..].split_once(':')?;
    let (tag, source_line) = head.split_once(',')?;
    let tag = tag.parse::<u32>().ok()?;
    let file = files.get(&tag).cloned()?;
    let source_line = source_line.parse::<usize>().ok()?;
    if source_line == 0 {
        return None;
    }

    let mut fields = rest.split(&[':', ','][..]);
    let h = fields.next()?.parse::<f32>().ok()?;
    let v = fields.next()?.parse::<f32>().ok()?;
    let width = fields
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.0);
    let height = fields
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.0);
    let depth = fields
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.0);

    Some(Record {
        page,
        file,
        line: source_line.saturating_sub(1),
        x: h * unit / SP,
        y: v * unit / SP,
        width: width * unit / SP,
        height: (height + depth) * unit / SP,
    })
}

fn same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => left.ends_with(right) || right.ends_with(left),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
SyncTeX Version:1
Input:1:/tmp/paper.tex
Input:2:/tmp/sections/intro.tex
Output:pdf
Magnification:1000
Unit:1
X Offset:0
Y Offset:0
Content:
{1
[1,13:4736286,49472472:30785868,41930978,0
(1,13:12081165,8334216:16096107,792722,226492
x1,13:12081165,8334216
)
(1,14:17704867,10328151:4848705,550504,157287
x1,14:17704867,10328151
)
{2
(2,1:4736286,18829880:4147221,660603,188744
x2,1:4736286,18829880
)
}
";

    #[test]
    fn forward_finds_the_line_and_page() {
        let synctex = SyncTex::parse(SAMPLE, Path::new("/tmp"));
        let rects = synctex.forward(Path::new("/tmp/paper.tex"), 12);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].page, 0);
        assert!(rects[0].width > 100.0);
        assert!(rects[0].height > 10.0);
    }

    #[test]
    fn forward_uses_a_nearby_line() {
        let synctex = SyncTex::parse(SAMPLE, Path::new("/tmp"));
        let rects = synctex.forward(Path::new("/tmp/paper.tex"), 15);
        assert_eq!(rects.len(), 1);
        assert!(rects[0].y > 100.0);
    }

    #[test]
    fn inverse_finds_the_source_line() {
        let synctex = SyncTex::parse(SAMPLE, Path::new("/tmp"));
        let (file, line) = synctex.inverse(0, 200.0, 130.0).expect("a record");
        assert_eq!(file, PathBuf::from("/tmp/paper.tex"));
        assert_eq!(line, 12);
    }
}

#[cfg(test)]
mod real_tests {
    use super::*;

    #[test]
    #[ignore = "reads the paper build in the cache"]
    fn reads_the_cached_synctex() {
        let path = crate::config::paths::cache_dir().join("phitex/out/paper/paper.synctex.gz");
        let synctex = SyncTex::open(&path).expect("open");
        let rects = synctex.forward(Path::new("testdata/paper/paper.tex"), 12);
        assert!(!synctex.is_empty());
        assert!(!rects.is_empty());
    }
}
