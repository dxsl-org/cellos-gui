// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! [`TextRun`]: a line of text as positioned glyphs, the form every backend
//! draws. Text is shaped with OpenType rules and font fallback (see
//! `shape.rs`); mixed-direction text is split into level runs placed in
//! visual order (see `bidi.rs`). The shaping entry points and their cache
//! are in `run/shaping.rs`; carets, hit tests and selection boxes of a run
//! in `run/caret.rs`, painting in `run/draw.rs`.

mod caret;
mod clusters;
mod draw;
mod shaping;

pub use caret::{nearest_stop, visual_neighbor};

use alloc::vec::Vec;
use core::ops::Range;

use crate::fonts::FontId;

/// One positioned glyph of a [`TextRun`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id in `font`.
    pub glyph: u16,
    /// The font the glyph comes from (a fallback font for a character the
    /// requested font lacks).
    pub font: FontId,
    /// Pen position from the run's start, in pixels.
    pub x: f32,
    /// Offset from the baseline, in pixels (down is positive).
    pub y: f32,
    /// Byte offset in the source text of the cluster the glyph draws: glyphs
    /// of one grapheme (a letter with its marks, an emoji sequence) share it,
    /// and a ligature has the cluster of its first character.
    pub cluster: u32,
    /// Drawn in the font's own colours (an emoji), not the text colour;
    /// only with the `color-glyphs` feature.
    pub color: bool,
}

/// A piece of a [`TextRun`] at one bidi embedding level.
#[derive(Clone, Debug, PartialEq)]
pub struct BidiRun {
    /// The bytes of the run's text it shows.
    pub range: Range<usize>,
    /// Its embedding level (odd: right to left).
    pub level: u8,
    /// Its glyphs, as indices into [`TextRun::glyphs`].
    pub glyphs: Range<usize>,
    /// Its left edge from the run's start, in pixels.
    pub x: f32,
    /// Its advance width.
    pub width: f32,
}

/// A shaped line: glyphs with positions, at one size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextRun {
    /// The glyphs in visual order (left to right on screen, whatever the
    /// direction).
    pub glyphs: Vec<ShapedGlyph>,
    /// Size in pixels per em.
    pub px: f32,
    /// Advance width of the whole run.
    pub width: f32,
    /// Line top to baseline.
    pub ascent: f32,
    /// Line box height.
    pub line_height: f32,
    /// The paragraph embedding level the run was shaped at, its base
    /// direction: `0` left to right, `1` right to left (a right-to-left
    /// line aligns to the right by default).
    pub level: u8,
    /// Empty when the whole run reads in the direction of `level` (all
    /// left-to-right text, all right-to-left text); else every piece of it,
    /// one per level run, in visual order.
    pub bidi_runs: Vec<BidiRun>,
    /// Bytes of the text it was shaped from.
    pub len: usize,
}

impl TextRun {
    /// Whether the run's base direction is right to left.
    pub fn is_rtl(&self) -> bool {
        self.level & 1 == 1
    }

    /// Whether any of it is right to left: carets and selections need the
    /// bidi-aware paths of this type rather than left-to-right pen order.
    pub fn is_bidi(&self) -> bool {
        self.is_rtl() || !self.bidi_runs.is_empty()
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
