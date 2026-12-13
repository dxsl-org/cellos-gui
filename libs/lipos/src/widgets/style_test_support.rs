// SPDX-License-Identifier: MIT OR Apache-2.0
//! A canvas that records what widgets draw, for paint tests.
extern crate alloc;
use alloc::{string::String, vec, vec::Vec};

use alloc::collections::BTreeMap;

use crate::canvas::{Bitmap, BoxShadow, Canvas, Color, Paint, Radii};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::text::{FontId, Fonts, TextRun};
use crate::theme::Theme;

/// One recorded drawing operation.
pub(crate) enum Op {
    /// A square fill (clipped) or a rounded fill (unclipped geometry).
    Fill(Rect, Color),
    Stroke(Color),
    Line(Color),
    Text(String, Color),
}

/// Everything painted on a 400×300 surface.
pub(crate) struct Recording(pub(crate) Vec<Op>);

struct Recorder {
    ops: Vec<Op>,
    clips: Vec<Rect>,
    /// Glyph to character, to record runs as text.
    chars: BTreeMap<(FontId, u16), char>,
}

impl Recorder {
    fn clip(&self) -> Rect {
        *self.clips.last().expect("the surface clip is never popped")
    }
}

impl Canvas for Recorder {
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if let Some(clipped) = rect.intersect(&self.clip()) {
            self.ops.push(Op::Fill(clipped, color));
        }
    }
    fn fill_round_rect(&mut self, rect: Rect, _radii: Radii, paint: &Paint) {
        if rect.intersect(&self.clip()).is_some() {
            self.ops.push(Op::Fill(rect, solid(paint)));
        }
    }
    fn stroke_round_rect(&mut self, rect: Rect, _radii: Radii, _width: f32, paint: &Paint) {
        if rect.intersect(&self.clip()).is_some() {
            self.ops.push(Op::Stroke(solid(paint)));
        }
    }
    fn draw_line(&mut self, _a: Point, _b: Point, color: Color) {
        self.ops.push(Op::Line(color));
    }
    fn stroke_line(&mut self, _a: Point, _b: Point, _width: f32, color: Color) {
        self.ops.push(Op::Line(color));
    }
    fn draw_text_run(&mut self, _pos: Point, run: &TextRun, color: Color, fonts: &Fonts) {
        let chars = &mut self.chars;
        let text = run
            .glyphs
            .iter()
            .map(|g| {
                *chars
                    .entry((g.font, g.glyph))
                    .or_insert_with(|| char_of(fonts, g.font, g.glyph))
            })
            .collect();
        self.ops.push(Op::Text(text, color));
    }
    fn draw_bitmap(&mut self, _dest: Rect, _bitmap: &Bitmap) {}
    fn draw_shadow(&mut self, _rect: Rect, _radii: Radii, _shadow: &BoxShadow) {}
    fn push_opacity(&mut self, _alpha: f32) {}
    fn pop_opacity(&mut self) {}
    fn paint_layer(
        &mut self,
        _bounds: Rect,
        _style: &crate::canvas::LayerStyle,
        paint: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        paint(self);
    }
    fn push_clip(&mut self, rect: Rect, _radii: Radii) {
        let clip = rect.intersect(&self.clip()).unwrap_or(Rect::ZERO);
        self.clips.push(clip);
    }
    fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }
    fn clip_rect(&self) -> Option<Rect> {
        Some(self.clip())
    }
    fn width(&self) -> u32 {
        400
    }
    fn height(&self) -> u32 {
        300
    }
}

/// Record everything `paint` draws on a 400×300 canvas.
pub(crate) fn record(paint: impl FnOnce(&mut dyn Canvas)) -> Recording {
    let mut canvas = Recorder {
        ops: Vec::new(),
        clips: vec![Rect::new(0.0, 0.0, 400.0, 300.0)],
        chars: BTreeMap::new(),
    };
    paint(&mut canvas);
    Recording(canvas.ops)
}

/// Lay out `node` in a 400×300 root and record its paint under `theme`.
pub(crate) fn paint_node(node: &mut dyn Node, theme: &dyn Theme) -> Recording {
    let mut font = FontContext::default();
    node.layout(
        Constraints::root(Size::new(400.0, 300.0)),
        &mut crate::layout::LayoutCx::new(&mut font),
    );
    record(|canvas| {
        let mut cx = RenderCtx {
            canvas,
            font: &mut font,
            theme,
            frame: Default::default(),
        };
        node.paint(&mut cx);
    })
}

/// `(text, colour)` for every recorded text, in paint order.
pub(crate) fn texts(rec: &Recording) -> Vec<(String, Color)> {
    rec.0
        .iter()
        .filter_map(|op| match op {
            Op::Text(t, c) => Some((t.clone(), *c)),
            _ => None,
        })
        .collect()
}

/// Colour of the first text drawing exactly `text`.
pub(crate) fn text_color(rec: &Recording, text: &str) -> Option<Color> {
    texts(rec)
        .into_iter()
        .find(|(t, _)| t == text)
        .map(|(_, c)| c)
}

/// `(rect, colour)` for every recorded fill (square or rounded), in paint order.
pub(crate) fn fills(rec: &Recording) -> Vec<(Rect, Color)> {
    rec.0
        .iter()
        .filter_map(|op| match op {
            Op::Fill(r, c) => Some((*r, *c)),
            _ => None,
        })
        .collect()
}

/// Colours of every recorded rounded outline, in paint order.
pub(crate) fn strokes(rec: &Recording) -> Vec<Color> {
    rec.0
        .iter()
        .filter_map(|op| match op {
            Op::Stroke(c) => Some(*c),
            _ => None,
        })
        .collect()
}

/// Colours of every recorded line, in paint order.
pub(crate) fn lines(rec: &Recording) -> Vec<Color> {
    rec.0
        .iter()
        .filter_map(|op| match op {
            Op::Line(c) => Some(*c),
            _ => None,
        })
        .collect()
}

/// The color a recorded shape is filled with (a gradient records its start).
fn solid(paint: &Paint) -> Color {
    match paint {
        Paint::Solid(c) => *c,
        Paint::Linear(g) => g.at(0.0),
        Paint::Radial(g) => g.at(0.0),
    }
}

/// The character `glyph` of `font` draws (`?` when none of the common
/// Latin and Vietnamese letters maps to it).
fn char_of(fonts: &Fonts, font: FontId, glyph: u16) -> char {
    let candidates = (0x20u32..0x250)
        .chain(0x1EA0..0x1F00)
        .chain(0x2010..0x2030)
        .chain(0x25A0..0x25F0)
        .filter_map(char::from_u32);
    for c in candidates {
        let mut buf = [0u8; 4];
        let run = fonts.shape(c.encode_utf8(&mut buf), font, 16.0);
        if run
            .glyphs
            .first()
            .is_some_and(|g| g.glyph == glyph && g.font == font)
        {
            return c;
        }
    }
    '?'
}
