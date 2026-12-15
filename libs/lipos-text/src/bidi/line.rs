// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Shaping one line of mixed-direction text: each level run is shaped in
//! its own direction, then the runs are placed in visual order.

use alloc::vec::Vec;

use core::ops::Range;

use super::visual_order;
use crate::fonts::{FontId, Fonts};
use crate::run::{BidiRun, ShapedGlyph, TextRun};

impl Fonts {
    /// `line` with level runs `runs` (logical order, covering it) shaped in
    /// a paragraph at `base` (`0` or `1`). Kerning and ligatures do not
    /// cross level runs.
    pub(crate) fn shape_bidi(
        &self,
        line: &str,
        font: FontId,
        px: f32,
        spacing: f32,
        base: u8,
        runs: &[(Range<usize>, u8)],
    ) -> TextRun {
        let levels: Vec<u8> = runs.iter().map(|r| r.1).collect();
        let mut order = Vec::new();
        visual_order(&levels, &mut order);
        let mut glyphs = Vec::new();
        let mut pieces = Vec::with_capacity(runs.len());
        let mut scratch: Vec<ShapedGlyph> = Vec::new();
        let mut pen = 0.0;
        for &i in &order {
            let (range, level) = (runs[i].0.clone(), runs[i].1);
            let width = self.shape_into(
                &line[range.clone()],
                font,
                px,
                spacing,
                level & 1 == 1,
                &mut scratch,
            );
            let first = glyphs.len();
            let offset = range.start as u32;
            glyphs.extend(scratch.iter().map(|g| ShapedGlyph {
                x: g.x + pen,
                cluster: g.cluster + offset,
                ..*g
            }));
            pieces.push(BidiRun {
                range,
                level,
                glyphs: first..glyphs.len(),
                x: pen,
                width,
            });
            pen += width;
        }
        TextRun {
            glyphs,
            px,
            width: pen,
            ascent: self.ascent(font, px),
            line_height: self.line_height(font, px),
            level: base & 1,
            bidi_runs: pieces,
            len: line.len(),
        }
    }
}
