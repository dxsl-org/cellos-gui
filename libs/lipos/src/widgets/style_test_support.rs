// SPDX-License-Identifier: MIT OR Apache-2.0
//! A canvas that records what widgets draw, for paint tests.
extern crate alloc;
use alloc::{string::String, vec, vec::Vec};

use crate::canvas::{Canvas, Color, Font};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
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
    fn fill_round_rect(&mut self, rect: Rect, _radius: u32, color: Color) {
        if rect.intersect(&self.clip()).is_some() {
            self.ops.push(Op::Fill(rect, color));
        }
    }
    fn stroke_round_rect(&mut self, rect: Rect, _radius: u32, color: Color) {
        if rect.intersect(&self.clip()).is_some() {
            self.ops.push(Op::Stroke(color));
        }
    }
    fn draw_line(&mut self, _a: Point, _b: Point, color: Color) {
        self.ops.push(Op::Line(color));
    }
    fn draw_text(&mut self, _pos: Point, text: &str, _px: f32, color: Color, _font: &mut Font) {
        self.ops.push(Op::Text(String::from(text), color));
    }
    fn draw_image(&mut self, _dest: Rect, _pixels: &[u8], _src_stride: u32) {}
    fn clip_push(&mut self, rect: Rect) {
        let clip = rect.intersect(&self.clip()).unwrap_or(Rect::ZERO);
        self.clips.push(clip);
    }
    fn clip_pop(&mut self) {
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
