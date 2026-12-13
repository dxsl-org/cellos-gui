// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Paragraph`]: styled spans broken into lines and shaped, the one layout
//! `RichText`, Markdown blocks and text selection share.
//!
//! Lines break where Unicode allows (UAX #14: after spaces and hyphens,
//! between CJK ideographs; a word wider than the line breaks between
//! characters) and at `\n`. Each line's text is shaped once per span, so
//! kerning crosses word boundaries and painting never shapes again.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::ops::Range;

use super::span::TextSpan;
use crate::layout::Size;
use crate::text::{FontId, Fonts, TextRun};
use lipos_text::font_atlas::MAX_FONT_PX;
use lipos_text::layout::break_opportunities;

/// Spaces that may hang past a line's end, not drawn there.
const HANGING: [char; 4] = [' ', '\t', '\n', '\r'];

/// A size the font can draw: `requested`, clamped to `(0, MAX_FONT_PX]`;
/// `fallback` when it is not a finite positive number.
pub(crate) fn font_px(requested: f32, fallback: f32) -> f32 {
    if requested.is_finite() && requested > 0.0 {
        requested.min(MAX_FONT_PX)
    } else {
        fallback.clamp(1.0, MAX_FONT_PX)
    }
}

/// One shaped piece of a line: `spans[span].text[start..end]`.
#[derive(Clone, Debug)]
pub(crate) struct PlacedRun {
    pub span: u32,
    pub start: u32,
    pub end: u32,
    /// Left edge from the paragraph's left.
    pub x: f32,
    /// Index into [`Paragraph::lines`].
    pub line: u32,
    pub run: Rc<TextRun>,
}

/// One line's box.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub y: f32,
    pub height: f32,
    /// Line top to the shared baseline.
    pub ascent: f32,
}

/// Laid-out spans; positions are relative to the paragraph's top-left.
#[derive(Clone, Debug, Default)]
pub(crate) struct Paragraph {
    pub runs: Vec<PlacedRun>,
    pub lines: Vec<Line>,
    pub size: Size,
    /// Where each span starts in the text taken end to end.
    pub span_starts: Vec<usize>,
}

/// A unit lines break between: `flat[start..end]` in span `span`.
struct Atom {
    span: usize,
    start: usize,
    end: usize,
    /// A line may end before it.
    breakable: bool,
}

impl Paragraph {
    /// Lays out `spans` in lines at most `max_w` wide, `spacing` pixels
    /// apart; spans without a size use `base_px`. Linear in the text length.
    pub(crate) fn new(
        spans: &[TextSpan],
        max_w: f32,
        spacing: f32,
        base_px: f32,
        fonts: &Fonts,
    ) -> Self {
        let base_px = font_px(base_px, base_px);
        let mut span_starts = Vec::with_capacity(spans.len());
        let mut flat = String::new();
        for span in spans {
            span_starts.push(flat.len());
            flat.push_str(&span.text);
        }
        let style = |i: usize| {
            let span = &spans[i];
            (
                span.font(),
                font_px(span.size_px.unwrap_or(base_px), base_px),
            )
        };
        let atoms = atoms(&flat, &span_starts);
        // Greedy fill: `lines` holds the atom ranges of each line.
        let mut lines: Vec<Range<usize>> = Vec::new();
        let (mut first, mut x) = (0, 0.0f32);
        let mut atoms_out: Vec<Atom> = Vec::with_capacity(atoms.len());
        for atom in atoms {
            let (font, px) = style(atom.span);
            let text = &flat[atom.start..atom.end];
            let body = text.trim_end_matches(HANGING);
            let w_body = fonts.measure(body, font, px);
            if atom.breakable && x > 0.0 && x + w_body > max_w {
                lines.push(first..atoms_out.len());
                (first, x) = (atoms_out.len(), 0.0);
            }
            if x == 0.0 && w_body > max_w && !body.is_empty() {
                // Too wide for any line: break between characters.
                let cut = split_wide(fonts, font, px, &flat, atom, max_w);
                let last = cut.len() - 1;
                for (i, piece) in cut.into_iter().enumerate() {
                    let end = piece.end;
                    atoms_out.push(piece);
                    if i < last {
                        lines.push(first..atoms_out.len());
                        first = atoms_out.len();
                    } else {
                        let rest = &flat[atoms_out[atoms_out.len() - 1].start..end];
                        x = fonts.measure(rest.trim_end_matches(['\n', '\r']), font, px);
                    }
                }
            } else {
                x += fonts.measure(text.trim_end_matches(['\n', '\r']), font, px);
                atoms_out.push(atom);
            }
            if text.ends_with('\n') {
                lines.push(first..atoms_out.len());
                (first, x) = (atoms_out.len(), 0.0);
            }
        }
        if first < atoms_out.len() {
            lines.push(first..atoms_out.len());
        }
        let mut out = Self {
            span_starts,
            ..Self::default()
        };
        out.shape_lines(&flat, &atoms_out, &lines, spacing, fonts, &style);
        out
    }

    /// Shapes each line's text per span and stacks the lines.
    fn shape_lines(
        &mut self,
        flat: &str,
        atoms: &[Atom],
        lines: &[Range<usize>],
        spacing: f32,
        fonts: &Fonts,
        style: &dyn Fn(usize) -> (FontId, f32),
    ) {
        let (mut y, mut widest) = (0.0f32, 0.0f32);
        for range in lines {
            let line_atoms = &atoms[range.clone()];
            if line_atoms.is_empty() {
                continue;
            }
            let index = self.lines.len() as u32;
            let first_run = self.runs.len();
            let mut x = 0.0;
            let mut i = 0;
            while i < line_atoms.len() {
                let span = line_atoms[i].span;
                let mut j = i;
                while j + 1 < line_atoms.len() && line_atoms[j + 1].span == span {
                    j += 1;
                }
                let (start, mut end) = (line_atoms[i].start, line_atoms[j].end);
                if j + 1 == line_atoms.len() {
                    end = start + flat[start..end].trim_end_matches(HANGING).len();
                } else {
                    end = start + flat[start..end].trim_end_matches(['\n', '\r']).len();
                }
                let (font, px) = style(span);
                let run = fonts.shape_cached(&flat[start..end], font, px, 0.0);
                let base = self.span_starts[span];
                self.runs.push(PlacedRun {
                    span: span as u32,
                    start: (start - base) as u32,
                    end: (end - base) as u32,
                    x,
                    line: index,
                    run: Rc::clone(&run),
                });
                x += run.width;
                i = j + 1;
            }
            let placed = &self.runs[first_run..];
            let ascent = placed.iter().map(|r| r.run.ascent).fold(0.0, f32::max);
            let descent = placed
                .iter()
                .map(|r| r.run.line_height - r.run.ascent)
                .fold(0.0, f32::max);
            let height = if placed.is_empty() {
                let (font, px) = style(line_atoms[0].span);
                fonts.line_height(font, px)
            } else {
                ascent + descent
            };
            if !self.lines.is_empty() {
                y += spacing;
            }
            self.lines.push(Line { y, height, ascent });
            y += height;
            widest = widest.max(x);
        }
        let visible = self.runs.iter().any(|r| r.end > r.start);
        self.size = if visible {
            Size::new(widest, y)
        } else {
            Size::ZERO
        };
    }
}

/// The text cut at break opportunities and span boundaries.
fn atoms(flat: &str, span_starts: &[usize]) -> Vec<Atom> {
    if flat.is_empty() {
        return Vec::new();
    }
    let breaks: Vec<usize> = break_opportunities(flat).collect();
    let mut cuts: Vec<usize> = breaks
        .iter()
        .chain(span_starts.iter().skip(1))
        .copied()
        .filter(|&c| c > 0 && c < flat.len())
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.push(flat.len());
    let mut atoms = Vec::with_capacity(cuts.len());
    let mut start = 0;
    for end in cuts {
        // The last span starting here (earlier empty spans hold no text).
        let span = span_starts
            .partition_point(|&s| s <= start)
            .saturating_sub(1);
        atoms.push(Atom {
            span,
            start,
            end,
            breakable: start == 0 || breaks.binary_search(&start).is_ok(),
        });
        start = end;
    }
    atoms
}

/// `atom` (wider than `max_w`) cut between grapheme clusters into pieces
/// that fit, at least one cluster each.
fn split_wide(
    fonts: &Fonts,
    font: FontId,
    px: f32,
    flat: &str,
    atom: Atom,
    max_w: f32,
) -> Vec<Atom> {
    let text = &flat[atom.start..atom.end];
    let run = fonts.shape_cached(text, font, px, 0.0);
    let mut bounds = Vec::new();
    run.boundaries(text.len(), &mut bounds);
    let mut pieces = Vec::new();
    let (mut from, mut from_x) = (0usize, 0.0f32);
    let mut prev = (0usize, 0.0f32);
    for &(at, x) in &bounds[1..] {
        let hangs = text[..at].ends_with(HANGING);
        if !hangs && x - from_x > max_w && prev.0 > from {
            pieces.push((from, prev.0));
            (from, from_x) = prev;
        }
        prev = (at, x);
    }
    pieces.push((from, text.len()));
    pieces
        .into_iter()
        .enumerate()
        .map(|(i, (s, e))| Atom {
            span: atom.span,
            start: atom.start + s,
            end: atom.start + e,
            breakable: i > 0 || atom.breakable,
        })
        .collect()
}
