// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Text positions on a [`TextRun`]: caret x of each byte offset, the offset
//! under an x, the boxes of a selected range and visual caret movement.
//!
//! In mixed-direction text one offset between runs of different direction
//! has two candidate x positions (the trailing edge of the character before
//! it, the leading edge of the one after). The caret takes the side text of
//! the paragraph's direction would be typed at: after a character of the
//! paragraph's direction, its trailing edge; after one of the other
//! direction, the leading edge of the next character. At the text's start
//! and end it takes the edge of the only neighbour, or the line's outer
//! edge on that side when that neighbour goes against the paragraph's
//! direction (so every visual edge has an offset). Left-to-right text
//! without bidi pieces keeps a fast path that walks the glyphs once.

use alloc::vec::Vec;
use core::ops::Range;

use super::clusters::Cluster;
use super::TextRun;

/// Positions closer than this (pixels) are the same edge.
const SAME_X: f32 = 1e-3;

impl TextRun {
    /// Caret position of each cluster boundary: `(byte offset, x)` from `0`
    /// through `text_len` (the length of the text it was laid out from,
    /// which may end in spaces not shaped: they sit past the end side), in
    /// logical order, written to `out` (cleared first). Left to right the x
    /// positions only grow; in right-to-left and mixed-direction text they
    /// do not.
    pub fn boundaries(&self, text_len: usize, out: &mut Vec<(usize, f32)>) {
        out.clear();
        let shaped = self.len.min(text_len);
        if !self.is_bidi() {
            out.push((0, 0.0));
            for g in &self.glyphs {
                let at = g.cluster as usize;
                if at > 0 && at < shaped && out.last().is_some_and(|&(b, _)| b < at) {
                    out.push((at, g.x));
                }
            }
            if shaped > 0 {
                out.push((shaped, self.width));
            }
        } else {
            // A text edge whose cluster goes against the base direction
            // takes the line's outer edge on that side, which no other
            // offset reaches.
            let base_rtl = self.is_rtl();
            let start_x = if base_rtl { self.width } else { 0.0 };
            let mut prev: Option<Cluster> = None;
            self.for_each_logical(text_len, |c| {
                let x = match &prev {
                    None if c.rtl != base_rtl => start_x,
                    None => c.leading(),
                    Some(p) if p.rtl != base_rtl => c.leading(),
                    Some(p) => p.trailing(),
                };
                out.push((prev.as_ref().map_or(0, |p| p.bytes.end), x));
                prev = Some(c);
            });
            match prev {
                Some(p) if p.rtl != base_rtl => out.push((p.bytes.end, self.end_x())),
                Some(p) => out.push((p.bytes.end, p.trailing())),
                None => out.push((0, 0.0)),
            }
        }
        if out.last().is_some_and(|&(b, _)| b < text_len) {
            out.push((text_len, self.end_x()));
        }
    }

    /// The x of the run's end side: its right edge left to right, its left
    /// edge right to left.
    fn end_x(&self) -> f32 {
        if self.is_rtl() {
            0.0
        } else {
            self.width
        }
    }

    /// Advance of the text before each cluster boundary, in logical order:
    /// `(byte offset, width of the text before it)` from `0` through
    /// `text_len`, written to `out` (cleared first). What line breaking
    /// measures; the same as [`boundaries`](Self::boundaries) left to right.
    pub fn advances(&self, text_len: usize, out: &mut Vec<(usize, f32)>) {
        if !self.is_bidi() {
            return self.boundaries(text_len, out);
        }
        out.clear();
        out.push((0, 0.0));
        let mut sum = 0.0;
        self.for_each_logical(text_len, |c| {
            sum += c.x1 - c.x0;
            out.push((c.bytes.end, sum));
        });
        if out.last().is_some_and(|&(b, _)| b < text_len) {
            out.push((text_len, sum));
        }
    }

    /// The byte offset whose caret is nearest `x`; past the run's end side
    /// (the right of a left-to-right run, the left of a right-to-left one)
    /// the text's end, past its start side `0`.
    pub fn hit(&self, x: f32, text_len: usize) -> usize {
        let (before, after) = (x < 0.0, x > self.width);
        let (start_side, end_side) = if self.is_rtl() {
            (after, before)
        } else {
            (before, after)
        };
        if end_side {
            return text_len;
        }
        if start_side {
            return 0;
        }
        let mut stops = Vec::new();
        self.boundaries(text_len, &mut stops);
        nearest_stop(&stops, x)
    }

    /// The x spans, left to right, covered by the clusters of the byte
    /// `range`, written to `out` (cleared first): one span left to right,
    /// several where the range crosses a change of direction.
    pub fn selection(&self, range: Range<usize>, text_len: usize, out: &mut Vec<(f32, f32)>) {
        out.clear();
        if range.is_empty() {
            return;
        }
        self.for_each_visual(text_len, |c| {
            if !range.contains(&c.bytes.start) {
                return;
            }
            match out.last_mut() {
                Some(last) if (last.1 - c.x0).abs() < SAME_X => last.1 = c.x1,
                _ => out.push((c.x0, c.x1)),
            }
        });
    }
}

/// The offset among `stops` (`(offset, x)` in any order, as from
/// [`TextRun::boundaries`]) whose x is nearest `x`; of equally near ones the
/// last. `0` when there are none.
pub fn nearest_stop(stops: &[(usize, f32)], x: f32) -> usize {
    let mut best = (0, f32::INFINITY);
    for &(at, sx) in stops {
        let d = (sx - x).abs();
        if d <= best.1 {
            best = (at, d);
        }
    }
    best.0
}

/// The caret stop on screen right (`right`) or left of a caret at `x` among
/// a line's `stops` (from [`TextRun::boundaries`]): the nearest stop with a
/// different x on that side, for arrow keys that move visually. Stepping by
/// x, not by offset, moves a caret that is not on a stop too (inside a
/// ligature, after spaces past a wrapped line's end). Of stops at one x the
/// first in `stops` wins (the word's end rather than the spaces hanging
/// after it). `None` past the line's last stop on that side.
pub fn visual_neighbor(stops: &[(usize, f32)], x: f32, right: bool) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for &(at, sx) in stops {
        let (side, nearer) = if right {
            (sx > x + SAME_X, best.is_none_or(|b| sx < b.1 - SAME_X))
        } else {
            (sx < x - SAME_X, best.is_none_or(|b| sx > b.1 + SAME_X))
        };
        if side && nearer {
            best = Some((at, sx));
        }
    }
    best.map(|b| b.0)
}

#[cfg(test)]
#[path = "caret_tests.rs"]
mod tests;
