// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a `TextEdit` shows and where: its lines (masked for passwords, with
//! the input method's composition in place), caret and selection geometry,
//! hit testing, and the scroll that keeps the caret in view.
//!
//! A right-to-left paragraph's lines sit at the right of the field. In
//! mixed-direction text caret x positions are not in offset order (see
//! `TextRun::boundaries`), so hits and selection boxes come from the shaped
//! runs and a selection may be several boxes on one line.

mod map;
mod paint;

extern crate alloc;
use alloc::vec::Vec;
use core::ops::Range;

use map::{displayed, Map};

use crate::font_context::FontContext;
use crate::layout::{Point, Rect};
use crate::text::{LayoutOptions, TextLayout, TextStyle};
use lipos_text::run::visual_neighbor;

/// The character a password shows for each of its characters.
pub(crate) const MASK: char = '•';

/// How a field shows its text.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub style: TextStyle,
    pub multiline: bool,
    pub password: bool,
}

/// One field's laid-out text. Offsets kept here are source byte offsets.
#[derive(Default)]
pub(crate) struct View {
    pub layout: TextLayout,
    /// Per line: each cluster boundary as (source byte, caret x from the
    /// text origin), in source order.
    pub stops: Vec<Vec<(usize, f32)>>,
    /// Per line: where its run starts, from the text origin (right to left
    /// lines are moved to the right edge).
    pub line_x: Vec<f32>,
    map: Map,
    /// The displayed text's composition, as a display byte range, if any.
    pub preedit: Option<Range<usize>>,
    /// Content offset: `x` scrolls a single line, `y` a multiline field.
    pub scroll: Point,
}

impl View {
    /// Lay out `text` (with `preedit` composing at `at`) to `width` pixels.
    pub fn build(
        text: &str,
        preedit: Option<(&str, usize)>,
        look: &Look,
        font: &FontContext,
        width: f32,
    ) -> Self {
        let (shown, map) = displayed(text, preedit, look.password);
        let options = LayoutOptions {
            max_width: if look.multiline { width } else { f32::INFINITY },
            wrap: look.multiline,
            ..font.options(&look.style)
        };
        let layout = font.fonts().layout(&shown, &options);
        let mut stops = Vec::with_capacity(layout.lines.len());
        let mut line_x = Vec::with_capacity(layout.lines.len());
        let mut bounds = Vec::new();
        for line in &layout.lines {
            let shift = if line.run.is_rtl() {
                (width - line.run.width).max(0.0)
            } else {
                0.0
            };
            line.run.boundaries(line.range.len(), &mut bounds);
            let start = line.range.start;
            stops.push(
                bounds
                    .iter()
                    .map(|&(b, x)| (map.source(start + b), shift + x))
                    .collect(),
            );
            line_x.push(shift);
        }
        let preedit = preedit
            .filter(|(p, _)| !p.is_empty())
            .map(|(p, at)| map.display(at)..map.display(at) + p.len());
        Self {
            layout,
            stops,
            line_x,
            map,
            preedit,
            scroll: Point::ZERO,
        }
    }

    /// Whether any line has right-to-left text: arrow keys then move the
    /// caret visually.
    pub fn is_bidi(&self) -> bool {
        self.layout.lines.iter().any(|l| l.run.is_bidi())
    }

    /// The source byte of the caret stop on screen right (`right`) or left
    /// of the caret of `at` on its line; `None` at the line's visual end.
    /// Steps from where the caret shows, so a caret between stops (inside
    /// a ligature) moves too.
    pub fn visual_step(&self, at: usize, right: bool) -> Option<usize> {
        let (row, x) = self.locate(at);
        visual_neighbor(self.stops.get(row)?, x, right)
    }

    /// Where the caret goes from line `row` past its visual end toward
    /// `right`: the next line's start when that side is where the line's
    /// text continues (the right of a left-to-right line), else the previous
    /// line's end; `None` past the first or last line.
    pub fn step_off_line(&self, row: usize, right: bool) -> Option<usize> {
        let rtl = self.layout.lines.get(row)?.run.is_rtl();
        if right != rtl {
            return self.stops.get(row + 1)?.first().map(|s| s.0);
        }
        let here = self.stops[row].first().map(|s| s.0);
        let above = self.stops.get(row.checked_sub(1)?)?;
        // A wrapped line's end is the next line's start: one stop before it.
        above.iter().rev().map(|s| s.0).find(|&s| Some(s) != here)
    }

    pub fn line_height(&self) -> f32 {
        self.layout.line_height
    }

    /// The line showing source byte `at` and the x of `at` in it.
    pub fn locate(&self, at: usize) -> (usize, f32) {
        let mut found = (0, 0.0);
        for (i, stops) in self.stops.iter().enumerate() {
            let (first, last) = (
                stops.first().map_or(0, |s| s.0),
                stops.last().map_or(0, |s| s.0),
            );
            if at < first {
                break;
            }
            if let Some(&(_, x)) = stops.iter().rev().find(|s| s.0 <= at) {
                found = (i, x);
            }
            // A boundary shared with the next line belongs to the next line.
            if at < last {
                break;
            }
        }
        found
    }

    /// The source byte nearest to `p`, a point relative to the text origin.
    pub fn hit(&self, p: Point) -> usize {
        if self.stops.is_empty() {
            return 0;
        }
        let row = (p.y / self.line_height().max(1.0)).max(0.0) as usize;
        self.hit_in_line(row.min(self.stops.len() - 1), p.x)
    }

    /// The source byte nearest to `x` on line `row`.
    pub fn hit_in_line(&self, row: usize, x: f32) -> usize {
        let Some(line) = self.layout.lines.get(row) else {
            return 0;
        };
        let at = line.run.hit(x - self.line_x[row], line.range.len());
        self.map.source(line.range.start + at)
    }

    /// The caret rectangle of source byte `at`, relative to the text origin.
    pub fn caret(&self, at: usize) -> Rect {
        let (row, x) = self.locate(at);
        let h = self.line_height();
        Rect::new(x, row as f32 * h, 1.0, h)
    }

    /// The caret rectangle of byte `at` of the shown text (the composition
    /// included), relative to the text origin.
    pub fn display_caret(&self, at: usize) -> Rect {
        let h = self.line_height();
        let mut found = Rect::new(0.0, 0.0, 1.0, h);
        let mut bounds = Vec::new();
        for (row, line) in self.layout.lines.iter().enumerate() {
            if at < line.range.start {
                break;
            }
            // A boundary shared with the next line belongs to the next line.
            if at <= line.range.end {
                line.run.boundaries(line.range.len(), &mut bounds);
                let rel = at - line.range.start;
                if let Some(&(_, x)) = bounds.iter().rev().find(|s| s.0 <= rel) {
                    found = Rect::new(self.line_x[row] + x, row as f32 * h, 1.0, h);
                }
            }
        }
        found
    }

    /// Per line, the x spans under the composition (see [`spans`](Self::spans)).
    pub fn composition_spans(&self) -> Vec<(usize, f32, f32)> {
        self.preedit
            .clone()
            .map_or_else(Vec::new, |range| self.display_spans(range))
    }

    /// Per line, the x spans covered by the source range `sel`: one per
    /// line left to right, several where directions mix.
    pub fn spans(&self, sel: Range<usize>) -> Vec<(usize, f32, f32)> {
        self.display_spans(self.map.shown(sel.start)..self.map.shown(sel.end))
    }

    /// [`spans`](Self::spans) of a range of the shown text.
    fn display_spans(&self, shown: Range<usize>) -> Vec<(usize, f32, f32)> {
        let (from, to) = (shown.start, shown.end);
        let mut out = Vec::new();
        let mut xs = Vec::new();
        for (row, line) in self.layout.lines.iter().enumerate() {
            let r = &line.range;
            let (a, b) = (from.max(r.start), to.min(r.end));
            if a >= b {
                continue;
            }
            line.run
                .selection(a - r.start..b - r.start, r.len(), &mut xs);
            let shift = self.line_x[row];
            out.extend(
                xs.iter()
                    .filter(|&&(x0, x1)| x1 > x0)
                    .map(|&(x0, x1)| (row, shift + x0, shift + x1)),
            );
        }
        out
    }

    /// Scroll so `caret` (relative to the text origin) is inside a `view`
    /// of the given size.
    pub fn reveal(&mut self, caret: Rect, view: (f32, f32), multiline: bool) {
        let (w, h) = view;
        if multiline {
            let content = self.layout.height;
            let mut y = self.scroll.y;
            if caret.y < y {
                y = caret.y;
            } else if caret.y + caret.h > y + h {
                y = caret.y + caret.h - h;
            }
            self.scroll.y = y.min((content - h).max(0.0)).max(0.0);
        } else {
            let content = self.layout.width + 1.0;
            let mut x = self.scroll.x;
            if caret.x < x {
                x = caret.x;
            } else if caret.x + 1.0 > x + w {
                x = caret.x + 1.0 - w;
            }
            self.scroll.x = x.min((content - w).max(0.0)).max(0.0);
        }
    }
}
