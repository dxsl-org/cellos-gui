// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! A paragraph's embedding levels, resolved once over the whole paragraph
//! (rules X1 to I2: a weak character at a line's start still sees the
//! strong character that ended the previous line), then read per line with
//! rule L1 for that line's end.

use alloc::vec::Vec;
use core::ops::Range;

use unicode_bidi::{BidiClass, Level, ParagraphBidiInfo};
use unicode_segmentation::UnicodeSegmentation;

/// The resolved levels of one paragraph (no `\n` inside).
#[derive(Debug)]
pub struct ParagraphLevels<'a> {
    info: ParagraphBidiInfo<'a>,
}

impl<'a> ParagraphLevels<'a> {
    /// Resolves `paragraph` at base level `base` (`0` or `1`).
    pub fn new(paragraph: &'a str, base: u8) -> Self {
        let level = if base & 1 == 1 {
            Level::rtl()
        } else {
            Level::ltr()
        };
        Self {
            info: ParagraphBidiInfo::new(paragraph, Some(level)),
        }
    }

    /// The paragraph's base level, `0` or `1`.
    pub fn base(&self) -> u8 {
        self.info.paragraph_level.number()
    }

    /// The level runs of the line showing the bytes `line` of the paragraph,
    /// in logical order and relative to `line.start`: maximal ranges of
    /// grapheme clusters at one level, written to `out` (cleared first).
    /// Rule L1 puts whitespace before a separator or at the line's end back
    /// at the base level; a cluster takes its first character's level, so a
    /// joiner or a mark never splits it.
    pub fn line_runs(&self, line: Range<usize>, out: &mut Vec<(Range<usize>, u8)>) {
        out.clear();
        let text = &self.info.text[line.clone()];
        if text.is_empty() {
            return;
        }
        let base = self.base();
        let mut levels: Vec<u8> = self.info.levels[line.clone()]
            .iter()
            .map(|l| l.number())
            .collect();
        let mut spaces: Option<usize> = None;
        for (i, class) in self.info.original_classes[line].iter().enumerate() {
            use BidiClass::*;
            match class {
                WS | FSI | LRI | RLI | PDI | BN | LRE | RLE | LRO | RLO | PDF => {
                    spaces.get_or_insert(i);
                }
                S | B => {
                    levels[spaces.unwrap_or(i)..=i].fill(base);
                    spaces = None;
                }
                _ => spaces = None,
            }
        }
        if let Some(from) = spaces {
            levels[from..].fill(base);
        }
        for (start, cluster) in text.grapheme_indices(true) {
            let level = levels[start];
            let end = start + cluster.len();
            match out.last_mut() {
                Some((range, l)) if *l == level => range.end = end,
                _ => out.push((start..end, level)),
            }
        }
    }
}
