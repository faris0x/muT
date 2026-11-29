// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Kitty graphics protocol.
//!
//! Phase 0 only needs detection and a cleanup path. The transmit and placement
//! calls arrive with the preview in phase 4.

use std::io::Write;
use std::sync::OnceLock;

/// Detection is environment based for now. A real capability query is added
/// when the first image is transmitted.
pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        std::env::var_os("KITTY_WINDOW_ID").is_some()
            || std::env::var("TERM").is_ok_and(|term| term.contains("kitty"))
            || std::env::var("TERM_PROGRAM").is_ok_and(|program| program == "ghostty")
    })
}

/// Remove every image this terminal is holding. Called on exit and on panic so
/// a crash cannot leave pictures on the screen.
pub fn delete_all(out: &mut impl Write) {
    let _ = out.write_all(b"\x1b_Ga=d,d=A\x1b\\");
    let _ = out.flush();
}
