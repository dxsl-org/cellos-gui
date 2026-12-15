// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mapping between points and text positions of a [`Paragraph`]: hits,
//! selection boxes and selected text. Positions are byte offsets into the
//! spans' text taken end to end; points are paragraph-relative.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use super::paragraph::{Paragraph, PlacedRun};
use super::span::TextSpan;
use crate::layout::{Point, Rect};

impl Paragraph {
    /// Bytes of text the paragraph holds.
    pub(crate) fn text_len(&self, spans: &[TextSpan]) -> usize {
        spans.iter().map(|s| s.text.len()).sum()
    }

    /// The text positions `r` covers.
    fn run_range(&self, r: &PlacedRun) -> Range<usize> {
        let base = self.span_starts[r.span as usize] + r.start as usize;
        base..base + (r.end - r.start) as usize
    }

    /// The position nearest `p`: the line at its height (clamped to the
    /// first and last), then the cluster boundary nearest its x. Where two
    /// runs meet at a change of direction the shared edge is the position of
    /// the run in the line's direction, as a caret puts it (see
    /// `TextRun::boundaries`). At or past the line's end side (the right of
    /// a left-to-right line) the line's logical end, at or past its start
    /// side its logical start, as `TextRun::hit` does. A line without runs
    /// (an empty line) maps to the end of the text before it.
    pub(crate) fn hit(&self, p: Point) -> usize {
        let index = self.lines.iter().rposition(|l| l.y <= p.y).unwrap_or(0);
        let rtl = self.lines.get(index).is_some_and(|l| l.level & 1 == 1);
        let line = index as u32;
        let on_line = || self.runs.iter().filter(move |r| r.line == line);
        let left = on_line().map(|r| r.x).fold(f32::INFINITY, f32::min);
        let right = on_line()
            .map(|r| r.x + r.run.width)
            .fold(f32::NEG_INFINITY, f32::max);
        if left <= right {
            let (start_side, end_side) = if rtl {
                (p.x >= right, p.x <= left)
            } else {
                (p.x <= left, p.x >= right)
            };
            if end_side {
                return on_line().map(|r| self.run_range(r).end).max().unwrap_or(0);
            }
            if start_side {
                return on_line()
                    .map(|r| self.run_range(r).start)
                    .min()
                    .unwrap_or(0);
            }
        }
        let (mut best, mut best_d, mut best_along) = (None, f32::INFINITY, false);
        let mut bounds = Vec::new();
        for r in on_line() {
            let range = self.run_range(r);
            let along = r.run.is_rtl() == rtl;
            r.run.boundaries(range.len(), &mut bounds);
            for &(at, x) in &bounds {
                let d = (r.x + x - p.x).abs();
                let tie = (d - best_d).abs() < 1e-3;
                if (d < best_d && !tie) || (tie && along && !best_along) {
                    (best, best_d, best_along) = (Some(range.start + at), d, along);
                }
            }
        }
        best.unwrap_or_else(|| {
            let before = self.runs.iter().take_while(|r| r.line < line).last();
            before.map_or(0, |r| self.run_range(r).end)
        })
    }

    /// Boxes covering `range`, paragraph-relative, one per run it touches
    /// (a run is one direction, so a line with mixed directions may need
    /// several).
    pub(crate) fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>) {
        let mut spans = Vec::new();
        for r in &self.runs {
            let run = self.run_range(r);
            let (from, to) = (range.start.max(run.start), range.end.min(run.end));
            if from >= to {
                continue;
            }
            r.run
                .selection(from - run.start..to - run.start, run.len(), &mut spans);
            let line = &self.lines[r.line as usize];
            for &(x0, x1) in &spans {
                out.push(Rect::new(r.x + x0, line.y, (x1 - x0).max(1.0), line.height));
            }
        }
    }

    /// The text of `range`.
    pub(crate) fn text_in(&self, spans: &[TextSpan], range: Range<usize>) -> String {
        let mut out = String::new();
        for (span, &start) in spans.iter().zip(&self.span_starts) {
            let end = start + span.text.len();
            let (from, to) = (range.start.max(start), range.end.min(end));
            if from < to {
                if let Some(text) = span.text.get(from - start..to - start) {
                    out.push_str(text);
                }
            }
        }
        out
    }
}
