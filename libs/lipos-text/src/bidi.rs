// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Bidirectional text (Unicode Bidirectional Algorithm, UAX #9): the
//! direction of a paragraph, the embedding level of each piece of a line and
//! the visual order of pieces (rule L2).
//!
//! Levels are resolved over a whole paragraph ([`ParagraphLevels`]) and
//! read per laid-out line (rule L1 at the line's end), so a wrapped line
//! orders its text as UAX #9 says: digits after Arabic on the previous line
//! stay Arabic numbers. A line that is the whole paragraph is resolved from
//! its own text.
//!
//! Text without right-to-left characters or explicit direction controls
//! ([`needs_bidi`] is `false`) in a left-to-right paragraph skips the
//! algorithm: it is one left-to-right run.

mod line;
mod paragraph;

pub use paragraph::ParagraphLevels;

use alloc::vec::Vec;
use core::ops::Range;

use unicode_bidi::BidiClass;

/// The direction of a paragraph: which side its lines start on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDirection {
    /// From the paragraph's first strong character (UAX #9 rules P2 and
    /// P3): right to left when it is Hebrew, Arabic or another right-to-left
    /// script, else left to right.
    #[default]
    Auto,
    /// Left to right whatever the text.
    LeftToRight,
    /// Right to left whatever the text.
    RightToLeft,
}

impl TextDirection {
    /// The paragraph embedding level of `paragraph`: `0` left to right, `1`
    /// right to left.
    pub fn base_level(self, paragraph: &str) -> u8 {
        match self {
            Self::LeftToRight => 0,
            Self::RightToLeft => 1,
            Self::Auto => auto_level(paragraph),
        }
    }

    /// The direction a paragraph resolved to at `level` (`Auto` resolved).
    pub fn of_level(level: u8) -> Self {
        if level & 1 == 1 {
            Self::RightToLeft
        } else {
            Self::LeftToRight
        }
    }
}

/// Rules P2 and P3. Below U+0590 nothing is strong right to left or an
/// isolate, so text whose first strong character comes before any later
/// one (a Latin, Greek or Cyrillic letter, after digits, spaces or
/// punctuation) is decided here; the rest by `unicode-bidi`.
fn auto_level(paragraph: &str) -> u8 {
    for c in paragraph.chars() {
        if c >= '\u{0590}' {
            let direction = unicode_bidi::get_base_direction(paragraph);
            return u8::from(direction == unicode_bidi::Direction::Rtl);
        }
        let strong = if c.is_ascii() {
            c.is_ascii_alphabetic()
        } else {
            unicode_bidi::bidi_class(c) == BidiClass::L
        };
        if strong {
            return 0;
        }
    }
    0
}

/// Whether `text` needs the bidirectional algorithm in a left-to-right
/// paragraph: it holds a right-to-left letter (Hebrew, Arabic, ...), an
/// Arabic digit or an explicit direction control. A fast scan; `false` for
/// ASCII without looking at characters.
pub fn needs_bidi(text: &str) -> bool {
    !text.is_ascii() && text.chars().any(is_bidi_trigger)
}

/// Every right-to-left letter, Arabic digit and explicit control lies in
/// these code point blocks (Hebrew to Arabic Extended, the RLM and the
/// embedding and isolate controls, the Hebrew and Arabic presentation forms,
/// the historic right-to-left scripts of planes 1), so other text never
/// looks the class up.
fn is_bidi_trigger(c: char) -> bool {
    use BidiClass::*;
    matches!(
        u32::from(c),
        0x0590..=0x08FF
            | 0x200F
            | 0x202A..=0x202E
            | 0x2066..=0x2069
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            | 0x10800..=0x10FFF
            | 0x1E800..=0x1EFFF
    ) && matches!(
        unicode_bidi::bidi_class(c),
        R | AL | AN | LRE | LRO | RLE | RLO | PDF | LRI | RLI | FSI | PDI
    )
}

/// The level runs of `line` taken as a whole paragraph at `base` (`0` or
/// `1`), in logical order (see [`ParagraphLevels::line_runs`]), written to
/// `out` (cleared first); empty for empty text.
pub fn level_runs(line: &str, base: u8, out: &mut Vec<(Range<usize>, u8)>) {
    if line.is_empty() {
        out.clear();
        return;
    }
    ParagraphLevels::new(line, base).line_runs(0..line.len(), out);
}

/// Rule L2: the visual order, left to right, of items given their levels in
/// logical order, as indices into `levels`, written to `out` (cleared
/// first). From the highest level down to the lowest odd one, every maximal
/// sequence of items at that level or higher is reversed.
pub fn visual_order(levels: &[u8], out: &mut Vec<usize>) {
    out.clear();
    out.extend(0..levels.len());
    let highest = levels.iter().copied().max().unwrap_or(0);
    let lowest_odd = levels.iter().copied().min().unwrap_or(0) | 1;
    let mut level = highest;
    while level >= lowest_odd {
        let mut i = 0;
        while i < out.len() {
            if levels[out[i]] < level {
                i += 1;
                continue;
            }
            let start = i;
            while i < out.len() && levels[out[i]] >= level {
                i += 1;
            }
            out[start..i].reverse();
        }
        level -= 1;
    }
}

#[cfg(test)]
#[path = "bidi_tests.rs"]
mod tests;
