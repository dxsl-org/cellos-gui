// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Text in lines: `\n` breaks, word wrapping and elision, as shaped runs.
//! Layout and paint use the same [`TextLayout`], so what is measured is what
//! is drawn.
//!
//! Each `\n`-separated paragraph takes one direction (see [`crate::bidi`]);
//! lines break in logical order, by the advance of the text before each
//! break, and every line is then reordered for display on its own.

use alloc::{string::String, vec::Vec};
use core::ops::Range;

use crate::bidi::{needs_bidi, ParagraphLevels, TextDirection};
use crate::fonts::{FontId, Fonts};
use crate::run::TextRun;

/// The end of an elided line.
pub const ELLIPSIS: &str = "…";

/// Spaces that may hang past a wrapped line's end and are not drawn there
/// (not the no-break space, which is part of a word).
const HANGING: [char; 3] = [' ', '\t', '\u{3000}'];

/// Byte offsets inside `text` where a line may break (the next line starts
/// there), in order, by the Unicode line breaking rules (UAX #14): after
/// spaces and hyphens, between CJK ideographs, never inside a word.
pub fn break_opportunities(text: &str) -> impl Iterator<Item = usize> + '_ {
    unicode_linebreak::linebreaks(text)
        .map(|(at, _)| at)
        .filter(move |&at| at < text.len())
}

/// How [`Fonts::layout`] breaks and fits text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutOptions {
    /// The font.
    pub font: FontId,
    /// Size in pixels per em.
    pub px: f32,
    /// Pixels added after every glyph.
    pub letter_spacing: f32,
    /// The width lines must fit (`f32::INFINITY`: no limit).
    pub max_width: f32,
    /// Break lines wider than `max_width` where [`break_opportunities`]
    /// allows (a word wider than a line breaks between characters).
    pub wrap: bool,
    /// End a line wider than `max_width` with [`ELLIPSIS`], cut to fit.
    pub elide: bool,
    /// Each paragraph's direction ([`TextDirection::Auto`]: from its first
    /// strong character).
    pub direction: TextDirection,
}

impl LayoutOptions {
    /// One line per `\n`-separated paragraph, nothing cut: the defaults
    /// for `font` at `px`.
    pub fn new(font: FontId, px: f32) -> Self {
        Self {
            font,
            px,
            letter_spacing: 0.0,
            max_width: f32::INFINITY,
            wrap: false,
            elide: false,
            direction: TextDirection::Auto,
        }
    }
}

/// One laid-out line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The bytes of the source text it shows (an elided line shows fewer,
    /// then the ellipsis).
    pub range: Range<usize>,
    /// The line, shaped; its `level` is its paragraph's direction (a
    /// right-to-left line starts at the right).
    pub run: TextRun,
}

/// A paragraph being wrapped: the whole text, where the paragraph starts in
/// it, its levels when it has right-to-left text, and scratch for a line's
/// level runs.
struct Wrapped<'a> {
    text: &'a str,
    offset: usize,
    levels: Option<&'a ParagraphLevels<'a>>,
    runs: Vec<(Range<usize>, u8)>,
}

/// Text broken into lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextLayout {
    /// The lines, top to bottom.
    pub lines: Vec<Line>,
    /// The widest line's width.
    pub width: f32,
    /// Line height times the number of lines.
    pub height: f32,
    /// Height of one line.
    pub line_height: f32,
}

impl Fonts {
    /// Break `text` into lines as `options` says.
    pub fn layout(&self, text: &str, options: &LayoutOptions) -> TextLayout {
        let line_height = self.line_height(options.font, options.px);
        let mut out = TextLayout {
            line_height,
            ..TextLayout::default()
        };
        let mut start = 0;
        for paragraph in text.split('\n') {
            let range = start..start + paragraph.len();
            start = range.end + 1;
            self.paragraph(text, range, options, &mut out.lines);
        }
        out.width = out.lines.iter().map(|l| l.run.width).fold(0.0, f32::max);
        out.height = line_height * out.lines.len() as f32;
        out
    }

    fn shape_line(&self, text: &str, o: &LayoutOptions) -> TextRun {
        let run = self.shape_directed(text, o.font, o.px, o.letter_spacing, o.direction);
        TextRun::clone(&run)
    }

    fn paragraph(&self, text: &str, range: Range<usize>, o: &LayoutOptions, lines: &mut Vec<Line>) {
        let para = &text[range.clone()];
        let base = o.direction.base_level(para);
        // Every line of the paragraph keeps the paragraph's direction.
        let o = &LayoutOptions {
            direction: TextDirection::of_level(base),
            ..*o
        };
        let run = self.shape_line(para, o);
        if run.width <= o.max_width || !(o.wrap || o.elide) {
            lines.push(Line { range, run });
            return;
        }
        if !o.wrap {
            lines.push(self.elided(text, range, &run, o));
            return;
        }
        let mut bounds = Vec::new();
        run.advances(para.len(), &mut bounds);
        // Lines read their levels from the whole paragraph.
        let levels = (base == 1 || needs_bidi(para)).then(|| ParagraphLevels::new(para, base));
        let mut wrapped = Wrapped {
            text,
            offset: range.start,
            levels: levels.as_ref(),
            runs: Vec::new(),
        };
        let mut opportunities = break_opportunities(para).peekable();
        // (byte, x) of cluster boundaries.
        let mut line_start = 0usize;
        let mut line_x = 0.0f32;
        let mut last_break: Option<(usize, f32)> = None;
        let mut i = 1;
        while i < bounds.len() {
            let (at, x) = bounds[i];
            // Trailing whitespace may hang past the edge.
            let hangs = para[..at].ends_with(HANGING);
            if !hangs && x - line_x > o.max_width && at > line_start {
                // Break at the last opportunity on this line, else before this cluster.
                let (end, next_x) = match last_break.filter(|&(b, _)| b > line_start) {
                    Some(space) => space,
                    None => {
                        let prev = bounds[i - 1];
                        if prev.0 > line_start {
                            prev
                        } else {
                            (at, x)
                        }
                    }
                };
                self.push_line(&mut wrapped, line_start..end, o, lines);
                line_start = end;
                line_x = next_x;
                last_break = None;
                continue;
            }
            while opportunities.next_if(|&b| b < at).is_some() {}
            if opportunities.next_if_eq(&at).is_some() {
                last_break = Some((at, x));
            }
            i += 1;
        }
        self.push_line(&mut wrapped, line_start..para.len(), o, lines);
    }

    /// The line showing bytes `r` of the paragraph `w` wraps.
    fn push_line(
        &self,
        w: &mut Wrapped<'_>,
        r: Range<usize>,
        o: &LayoutOptions,
        lines: &mut Vec<Line>,
    ) {
        let range = w.offset + r.start..w.offset + r.end;
        let shown = w.text[range.clone()].trim_end_matches(HANGING);
        let run = match w.levels {
            Some(levels) => {
                levels.line_runs(r.start..r.start + shown.len(), &mut w.runs);
                let style = (o.font, o.px, o.letter_spacing);
                TextRun::clone(&self.shape_runs(shown, style, levels.base(), &w.runs))
            }
            None => self.shape_line(shown, o),
        };
        lines.push(Line { range, run });
    }

    /// The longest start of `range` that fits with the ellipsis after it.
    fn elided(&self, text: &str, range: Range<usize>, run: &TextRun, o: &LayoutOptions) -> Line {
        let para = &text[range.clone()];
        let room = o.max_width - self.shape_line(ELLIPSIS, o).width;
        let mut bounds = Vec::new();
        run.advances(para.len(), &mut bounds);
        let keep = bounds
            .iter()
            .rev()
            .find(|&&(_, x)| x <= room)
            .map_or(0, |&(b, _)| b);
        let mut shown = String::from(para[..keep].trim_end_matches(' '));
        shown.push_str(ELLIPSIS);
        Line {
            range: range.start..range.start + keep,
            run: self.shape_line(&shown, o),
        }
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
