// Copyright (c) 2026 Faris Alfarhan
// SPDX-License-Identifier: AGPL-3.0-only

//! Document model: char-indexed rope, grapheme cursor, soft wrap and text
//! helpers. Transactions and undo join in the next step of phase 1.

pub mod bidi;
pub mod buffer;
pub mod complete;
pub mod cursor;
pub mod history;
pub mod outline;
pub mod pair;
pub mod search;
pub mod text;
pub mod wrap;
