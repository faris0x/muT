// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Kitty graphics protocol: upload once, place a crop, move the placement.
//!
//! The image is transmitted with zlib compression and placement parameters
//! that name a source rectangle, so zoom and pan cost a placement, not a new
//! upload.

use std::io::{self, Write};
use std::sync::OnceLock;

use base64::Engine as _;
use flate2::write::ZlibEncoder;
use flate2::Compression;

/// Detection is environment based.
pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        std::env::var_os("KITTY_WINDOW_ID").is_some()
            || std::env::var("TERM").is_ok_and(|term| term.contains("kitty"))
            || std::env::var("TERM_PROGRAM").is_ok_and(|program| program == "ghostty")
    })
}

/// Whether kitty is configured to leave RTL text in logical order. μT does
/// its own bidi, so kitty must not reverse the runs again.
pub fn force_ltr_enabled() -> bool {
    let path = std::env::var_os("KITTY_CONFIG_DIRECTORY")
        .map(std::path::PathBuf::from)
        .map(|directory| directory.join("kitty.conf"))
        .or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(std::path::PathBuf::from)
                .map(|base| base.join("kitty/kitty.conf"))
        })
        .or_else(|| {
            std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .map(|home| home.join(".config/kitty/kitty.conf"))
        });
    let Some(path) = path else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let mut enabled = false;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some(value) = line.strip_prefix("force_ltr") else {
            continue;
        };
        let value = value.trim().to_ascii_lowercase();
        enabled = matches!(value.as_str(), "yes" | "true" | "1" | "y");
    }
    enabled
}

/// Remove every image this terminal is holding.
pub fn delete_all(out: &mut impl Write) {
    let _ = out.write_all(b"\x1b_Ga=d,d=A\x1b\\");
    let _ = out.flush();
}

/// Upload `png` as image `id`, compressed, in chunks the protocol accepts.
pub fn upload(out: &mut impl Write, id: u32, png: &[u8]) -> io::Result<()> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(png)?;
    let compressed = encoder.finish()?;
    let base64_text = base64::engine::general_purpose::STANDARD.encode(&compressed);
    let payload = base64_text.as_bytes();
    let chunks: Vec<&[u8]> = payload.chunks(4096).collect();

    for (index, chunk) in chunks.iter().enumerate() {
        let more = u8::from(index + 1 < chunks.len());
        if index == 0 {
            write!(
                out,
                "\x1b_Ga=t,f=100,o=z,t=d,i={id},q=2,S={},m={more};",
                png.len()
            )?;
        } else {
            write!(out, "\x1b_Gm={more};")?;
        }
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    Ok(())
}

/// Upload raw RGBA pixels as image `id`. The terminal decodes nothing; this
/// is how JPEG, GIF and the other formats reach the graphics protocol.
pub fn upload_rgba(
    out: &mut impl Write,
    id: u32,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> io::Result<()> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(rgba)?;
    let compressed = encoder.finish()?;
    let base64_text = base64::engine::general_purpose::STANDARD.encode(&compressed);
    let payload = base64_text.as_bytes();
    let chunks: Vec<&[u8]> = payload.chunks(4096).collect();

    for (index, chunk) in chunks.iter().enumerate() {
        let more = u8::from(index + 1 < chunks.len());
        if index == 0 {
            write!(
                out,
                "\x1b_Ga=t,f=32,o=z,t=d,i={id},q=2,s={width},v={height},m={more};"
            )?;
        } else {
            write!(out, "\x1b_Gm={more};")?;
        }
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    Ok(())
}

/// Delete image `id` and all its placements.
pub fn delete_image(out: &mut impl Write, id: u32) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=i,i={id},q=2\x1b\\")
}

/// Delete placement 1 of image `id`.
pub fn delete_placement(out: &mut impl Write, id: u32) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=i,i={id},p=1,q=2\x1b\\")
}

/// Place image `id` at cell `at`, showing the source rectangle
/// `(x, y, width, height)` scaled into `(columns, rows)` cells.
pub fn place(
    out: &mut impl Write,
    id: u32,
    source: (u32, u32, u32, u32),
    cells: (u16, u16),
    at: (u16, u16),
) -> io::Result<()> {
    place_at(out, id, source, cells, at, 1)
}

/// Place image `id` at cell `at` on layer `z`.
pub fn place_at(
    out: &mut impl Write,
    id: u32,
    source: (u32, u32, u32, u32),
    cells: (u16, u16),
    at: (u16, u16),
    z: u8,
) -> io::Result<()> {
    let (x, y, width, height) = source;
    let (columns, rows) = cells;
    let (column, row) = at;
    write!(out, "\x1b7\x1b[{};{}H", row + 1, column + 1)?;
    write!(
        out,
        "\x1b_Ga=p,i={id},p=1,c={columns},r={rows},x={x},y={y},w={width},h={height},C=1,z={z},q=2\x1b\\"
    )?;
    out.write_all(b"\x1b8")
}
