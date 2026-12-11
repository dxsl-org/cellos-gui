// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a `TextEdit` shows and where: its lines (masked for passwords, with
//! the input method's composition in place), caret and selection geometry,
//! hit testing, and the scroll that keeps the caret in view.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use crate::font_context::FontContext;
use crate::layout::{Point, Rect};
use crate::text::{LayoutOptions, TextLayout, TextStyle};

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
    /// Per line: each cluster boundary as (source byte, x from the line start).
    pub stops: Vec<Vec<(usize, f32)>>,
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
        let mut bounds = Vec::new();
        for line in &layout.lines {
            line.run.boundaries(line.range.len(), &mut bounds);
            let start = line.range.start;
            stops.push(
                bounds
                    .iter()
                    .map(|&(b, x)| (map.source(start + b), x))
                    .collect(),
            );
        }
        let preedit = preedit
            .filter(|(p, _)| !p.is_empty())
            .map(|(p, at)| map.display(at)..map.display(at) + p.len());
        Self {
            layout,
            stops,
            preedit,
            scroll: Point::ZERO,
        }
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
        let Some(stops) = self.stops.get(row) else {
            return 0;
        };
        for pair in stops.windows(2) {
            if x < (pair[0].1 + pair[1].1) * 0.5 {
                return pair[0].0;
            }
        }
        stops.last().map_or(0, |s| s.0)
    }

    /// The caret rectangle of source byte `at`, relative to the text origin.
    pub fn caret(&self, at: usize) -> Rect {
        let (row, x) = self.locate(at);
        let h = self.line_height();
        Rect::new(x, row as f32 * h, 1.0, h)
    }

    /// Per line, the x span covered by the source range `sel`.
    pub fn spans(&self, sel: Range<usize>) -> Vec<(usize, f32, f32)> {
        let mut out = Vec::new();
        for (row, stops) in self.stops.iter().enumerate() {
            let inside: Vec<f32> = stops
                .iter()
                .filter(|s| sel.contains(&s.0) || s.0 == sel.end)
                .map(|s| s.1)
                .collect();
            if let (Some(&a), Some(&b)) = (inside.first(), inside.last()) {
                if b > a {
                    out.push((row, a, b));
                }
            }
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

/// Display-to-source offset mapping: identity, masked or with a composition.
struct Map {
    password: Option<Vec<usize>>,
    /// Where a composition is inserted (source byte) and its length.
    preedit: Option<(usize, usize)>,
}

impl Map {
    fn source(&self, display: usize) -> usize {
        let at = match self.preedit {
            Some((at, len)) if display >= at + len => display - len,
            Some((at, _)) if display > at => at,
            _ => display,
        };
        match &self.password {
            Some(starts) => starts.get(at / MASK.len_utf8()).copied().unwrap_or(0),
            None => at,
        }
    }

    fn display(&self, source: usize) -> usize {
        match &self.password {
            Some(starts) => {
                starts
                    .iter()
                    .position(|&s| s >= source)
                    .unwrap_or(starts.len() - 1)
                    * MASK.len_utf8()
            }
            None => source,
        }
    }
}

/// The text a field shows and how its offsets map back to `text`.
fn displayed(text: &str, preedit: Option<(&str, usize)>, password: bool) -> (String, Map) {
    let starts = password.then(|| {
        let mut s: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        s.push(text.len());
        s
    });
    let mut shown = match &starts {
        Some(s) => core::iter::repeat_n(MASK, s.len() - 1).collect(),
        None => String::from(text),
    };
    let mut map = Map {
        password: starts,
        preedit: None,
    };
    if let Some((p, at)) = preedit.filter(|(p, _)| !p.is_empty()) {
        let at_display = map.display(at);
        shown.insert_str(at_display, p);
        map.preedit = Some((at_display, p.len()));
    }
    (shown, map)
}
