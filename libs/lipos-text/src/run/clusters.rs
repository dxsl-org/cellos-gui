// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! The clusters of a [`TextRun`] as boxes on screen, with the bytes each
//! draws and its direction: what carets, hits and selections are built on.
//! Walked in place, left to right or in text order, without allocating.

use core::ops::Range;

use super::{BidiRun, TextRun};

/// One cluster of a run on screen: `bytes` of the text drawn between `x0`
/// and `x1`, right to left when `rtl`. Glyphs sharing a cluster offset are
/// one box, from its first glyph to the next box (its piece's end for the
/// last); a ligature over several characters is one box.
#[derive(Clone, Debug)]
pub(super) struct Cluster {
    pub bytes: Range<usize>,
    pub x0: f32,
    pub x1: f32,
    pub rtl: bool,
}

impl Cluster {
    /// The edge its text starts at.
    pub fn leading(&self) -> f32 {
        if self.rtl {
            self.x1
        } else {
            self.x0
        }
    }

    /// The edge its text ends at.
    pub fn trailing(&self) -> f32 {
        if self.rtl {
            self.x0
        } else {
            self.x1
        }
    }
}

impl TextRun {
    /// Calls `f` with each cluster, left to right.
    pub(super) fn for_each_visual(&self, text_len: usize, mut f: impl FnMut(Cluster)) {
        let whole = self.whole(text_len);
        for p in self.pieces(&whole) {
            let (first, end) = self.glyph_span(p);
            let mut i = first;
            while i < end {
                let j = self.group_end(i, end);
                f(self.cluster(p, i, j));
                i = j + 1;
            }
        }
    }

    /// Calls `f` with each cluster in text order.
    pub(super) fn for_each_logical(&self, text_len: usize, mut f: impl FnMut(Cluster)) {
        let whole = self.whole(text_len);
        let pieces = self.pieces(&whole);
        // Pieces are few: pick the next one by its start each time.
        let mut after: Option<usize> = None;
        while let Some(p) = pieces
            .iter()
            .filter(|p| after.is_none_or(|a| p.range.start > a))
            .min_by_key(|p| p.range.start)
        {
            after = Some(p.range.start);
            let (first, end) = self.glyph_span(p);
            if p.level & 1 == 0 {
                let mut i = first;
                while i < end {
                    let j = self.group_end(i, end);
                    f(self.cluster(p, i, j));
                    i = j + 1;
                }
            } else {
                let mut j = end;
                while j > first {
                    let i = self.group_start(first, j - 1);
                    f(self.cluster(p, i, j - 1));
                    j = i;
                }
            }
        }
    }

    /// The run as one piece, for a run without bidi pieces.
    fn whole(&self, text_len: usize) -> [BidiRun; 1] {
        [BidiRun {
            range: 0..self.len.min(text_len),
            level: self.level,
            glyphs: 0..self.glyphs.len(),
            x: 0.0,
            width: self.width,
        }]
    }

    fn pieces<'a>(&'a self, whole: &'a [BidiRun; 1]) -> &'a [BidiRun] {
        if self.bidi_runs.is_empty() {
            whole
        } else {
            &self.bidi_runs
        }
    }

    fn glyph_span(&self, p: &BidiRun) -> (usize, usize) {
        let end = p.glyphs.end.min(self.glyphs.len());
        (p.glyphs.start.min(end), end)
    }

    /// The last glyph before `end` of the cluster glyph `i` starts.
    fn group_end(&self, i: usize, end: usize) -> usize {
        let cluster = self.glyphs[i].cluster;
        let mut j = i;
        while j + 1 < end && self.glyphs[j + 1].cluster == cluster {
            j += 1;
        }
        j
    }

    /// The first glyph from `first` of the cluster glyph `j` ends.
    fn group_start(&self, first: usize, j: usize) -> usize {
        let cluster = self.glyphs[j].cluster;
        let mut i = j;
        while i > first && self.glyphs[i - 1].cluster == cluster {
            i -= 1;
        }
        i
    }

    /// The box of glyphs `i..=j` of piece `p`: from its first glyph's x to
    /// the next glyph's (the piece's edges at its ends); its bytes run from
    /// its cluster offset to its logical successor's (the piece's range at
    /// its ends).
    fn cluster(&self, p: &BidiRun, i: usize, j: usize) -> Cluster {
        let (first, end) = self.glyph_span(p);
        let at = |k: usize| (self.glyphs[k].cluster as usize).clamp(p.range.start, p.range.end);
        let rtl = p.level & 1 == 1;
        let x0 = if i == first { p.x } else { self.glyphs[i].x };
        let x1 = if j + 1 < end {
            self.glyphs[j + 1].x
        } else {
            p.x + p.width
        };
        let (logical_first, logical_last) = if rtl {
            (j + 1 == end, i == first)
        } else {
            (i == first, j + 1 == end)
        };
        let start = if logical_first { p.range.start } else { at(i) };
        let next = if rtl { i.checked_sub(1) } else { Some(j + 1) };
        let stop = match next {
            Some(k) if !logical_last => at(k),
            _ => p.range.end,
        };
        Cluster {
            bytes: start..stop,
            x0,
            x1,
            rtl,
        }
    }
}
