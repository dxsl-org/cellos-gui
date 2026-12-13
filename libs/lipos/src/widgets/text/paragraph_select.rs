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
    /// first and last), then the cluster boundary nearest its x. A line
    /// without runs (an empty line) maps to the end of the text before it.
    pub(crate) fn hit(&self, p: Point) -> usize {
        let line = self.lines.iter().rposition(|l| l.y <= p.y).unwrap_or(0) as u32;
        let (mut best, mut best_d) = (None, f32::INFINITY);
        let mut bounds = Vec::new();
        for r in self.runs.iter().filter(|r| r.line == line) {
            let range = self.run_range(r);
            r.run.boundaries(range.len(), &mut bounds);
            for &(at, x) in &bounds {
                let d = (r.x + x - p.x).abs();
                if d < best_d {
                    (best, best_d) = (Some(range.start + at), d);
                }
            }
        }
        best.unwrap_or_else(|| {
            let before = self.runs.iter().take_while(|r| r.line < line).last();
            before.map_or(0, |r| self.run_range(r).end)
        })
    }

    /// Boxes covering `range`, paragraph-relative, one per run it touches.
    pub(crate) fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>) {
        let mut bounds = Vec::new();
        for r in &self.runs {
            let run = self.run_range(r);
            let (from, to) = (range.start.max(run.start), range.end.min(run.end));
            if from >= to {
                continue;
            }
            r.run.boundaries(run.len(), &mut bounds);
            let x_at = |pos: usize| {
                bounds
                    .iter()
                    .find(|&&(at, _)| run.start + at >= pos)
                    .map_or(r.run.width, |&(_, x)| x)
            };
            let (x0, x1) = (x_at(from), x_at(to));
            let line = &self.lines[r.line as usize];
            out.push(Rect::new(r.x + x0, line.y, (x1 - x0).max(1.0), line.height));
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
