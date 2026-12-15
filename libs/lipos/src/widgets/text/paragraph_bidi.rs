// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shaping the lines of a [`Paragraph`](super::paragraph::Paragraph): a
//! line's text per span, and with right-to-left text also cut where the
//! bidi level changes and put in visual order (rule L2). Levels are
//! resolved once per `\n`-separated paragraph of the spans' text (UAX #9),
//! then read per line. Right-to-left paragraphs' lines are then moved to
//! the right edge.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::ops::Range;

use super::paragraph::{Atom, Paragraph, HANGING};
use crate::text::{FontId, Fonts, TextDirection, TextRun};
use lipos_text::bidi::{needs_bidi, visual_order, ParagraphLevels};

/// A shaped piece of a line: `(span, start, end, run)`, offsets in the
/// spans' text taken end to end.
pub(super) type Piece = (usize, usize, usize, Rc<TextRun>);

/// One `\n`-separated paragraph of the text: its bytes, base level, and
/// levels when it needs the bidirectional algorithm.
struct Section<'a> {
    range: Range<usize>,
    base: u8,
    levels: Option<ParagraphLevels<'a>>,
}

/// Shapes the lines of one text, top to bottom.
pub(super) struct LineShaper<'a> {
    flat: &'a str,
    /// Empty when the text has no right-to-left characters.
    sections: Vec<Section<'a>>,
    /// The section of the last line shaped.
    current: usize,
    pieces: Vec<(usize, usize, usize)>,
    runs: Vec<(Range<usize>, u8)>,
    cut: Vec<(usize, usize, usize, u8)>,
    order: Vec<usize>,
}

impl<'a> LineShaper<'a> {
    pub(super) fn new(flat: &'a str) -> Self {
        let mut sections = Vec::new();
        if needs_bidi(flat) {
            let mut start = 0;
            for text in flat.split('\n') {
                let base = TextDirection::Auto.base_level(text);
                let levels =
                    (base == 1 || needs_bidi(text)).then(|| ParagraphLevels::new(text, base));
                sections.push(Section {
                    range: start..start + text.len(),
                    base,
                    levels,
                });
                start += text.len() + 1;
            }
        }
        Self {
            flat,
            sections,
            current: 0,
            pieces: Vec::new(),
            runs: Vec::new(),
            cut: Vec::new(),
            order: Vec::new(),
        }
    }

    /// Shapes the line made of `line_atoms` (the next line down), appending
    /// its pieces to `out` in visual order; returns its paragraph's level.
    pub(super) fn shape(
        &mut self,
        line_atoms: &[Atom],
        fonts: &Fonts,
        style: &dyn Fn(usize) -> (FontId, f32, f32),
        out: &mut Vec<Piece>,
    ) -> u8 {
        let flat = self.flat;
        line_pieces(flat, line_atoms, &mut self.pieces);
        let (Some(first), Some(last)) = (self.pieces.first(), self.pieces.last()) else {
            return 0;
        };
        let (from, to) = (first.1, last.2);
        while self
            .sections
            .get(self.current)
            .is_some_and(|s| s.range.end < from)
        {
            self.current += 1;
        }
        let section = self.sections.get(self.current);
        let Some((section, levels)) = section.and_then(|s| Some((s, s.levels.as_ref()?))) else {
            out.extend(self.pieces.iter().map(|&(span, start, end)| {
                let (font, px, _) = style(span);
                let run = fonts.shape_cached(&flat[start..end], font, px, 0.0);
                (span, start, end, run)
            }));
            return section.map_or(0, |s| s.base);
        };
        let offset = section.range.start;
        levels.line_runs(from - offset..to - offset, &mut self.runs);
        self.cut.clear();
        for &(span, start, end) in &self.pieces {
            if start == end {
                // Nothing shown (a span of hanging spaces): keep its place.
                self.cut.push((span, start, end, section.base));
                continue;
            }
            for (range, l) in &self.runs {
                let (a, b) = ((from + range.start).max(start), (from + range.end).min(end));
                if a < b {
                    self.cut.push((span, a, b, *l));
                }
            }
        }
        let levels: Vec<u8> = self.cut.iter().map(|c| c.3).collect();
        visual_order(&levels, &mut self.order);
        out.extend(self.order.iter().map(|&i| {
            let (span, start, end, l) = self.cut[i];
            let (font, px, _) = style(span);
            let run = fonts.shape_uniform(&flat[start..end], font, px, 0.0, l & 1 == 1);
            (span, start, end, run)
        }));
        section.base
    }
}

/// The line's text per span in logical order, written to `out` (cleared
/// first): `(span, start, end)` in `flat`, spaces hanging at the line's end
/// and line breaks cut off.
fn line_pieces(flat: &str, line_atoms: &[Atom], out: &mut Vec<(usize, usize, usize)>) {
    out.clear();
    let mut i = 0;
    while i < line_atoms.len() {
        let span = line_atoms[i].span;
        let mut j = i;
        while j + 1 < line_atoms.len() && line_atoms[j + 1].span == span {
            j += 1;
        }
        let (start, end) = (line_atoms[i].start, line_atoms[j].end);
        let shown = if j + 1 == line_atoms.len() {
            flat[start..end].trim_end_matches(HANGING)
        } else {
            flat[start..end].trim_end_matches(['\n', '\r'])
        };
        out.push((span, start, start + shown.len()));
        i = j + 1;
    }
}

impl Paragraph {
    /// Moves right-to-left lines to the right edge: of `max_w` when it is
    /// finite (the paragraph then claims that width), else of the widest
    /// line.
    pub(super) fn align_right_to_left(&mut self, max_w: f32) {
        if self.size.w == 0.0 || self.lines.iter().all(|l| l.level & 1 == 0) {
            return;
        }
        if max_w.is_finite() {
            self.size.w = self.size.w.max(max_w);
        }
        let edge = self.size.w;
        for r in &mut self.runs {
            let line = &self.lines[r.line as usize];
            if line.level & 1 == 1 {
                r.x += (edge - line.width).max(0.0);
            }
        }
    }
}
