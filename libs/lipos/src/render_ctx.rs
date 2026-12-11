// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RenderCtx` — combined canvas + font context + theme for `Node::paint()`.
//!
//! Bundles a mutable canvas reference with the frame's `FontContext` and
//! active `Theme` so every widget has access to drawing primitives, scalable
//! glyphs, and design tokens through a single argument.
//!
//! # Why a struct instead of two arguments?
//!
//! `Node::paint()` is an object-safe trait method. Rust requires object-safe
//! methods to have no more than one unsized parameter (the receiver). Passing
//! two `&mut dyn …` arguments is fine syntactically but introducing `RenderCtx`
//! is cleaner, extensible, and avoids ambiguity at call sites.

use crate::canvas::{Canvas, Color};
use crate::font_context::FontContext;
use crate::layout::Point;
use crate::theme::Theme;

/// Combined draw surface + font state + active theme for one paint pass.
///
/// Passed by mutable reference through the entire widget tree during paint.
/// Containers forward `cx` directly to children — no intermediate clone or reborrow.
pub struct RenderCtx<'a> {
    /// The pixel drawing surface for this frame.
    pub canvas: &'a mut dyn Canvas,
    /// Font shared with the layout pass.
    pub font: &'a mut FontContext,
    /// Active design token set. Widgets read colors and spacing from here
    /// rather than hardcoding values.
    pub theme: &'a dyn Theme,
    /// How far past its bounds any node of the tree paints (drop shadows):
    /// [`paint_children`](crate::node::paint_children) culls with it.
    pub(crate) cull_margin: f32,
}

impl<'a> RenderCtx<'a> {
    /// Draw `text` in the layout font and size, its line top-left at `pos`.
    pub fn draw_text(&mut self, pos: Point, text: &str, color: Color) {
        let run = self.font.shape(text);
        self.canvas
            .draw_text_run(pos, &run, color, self.font.fonts());
    }

    /// [`draw_text`](Self::draw_text) at `size_px` instead of the layout size.
    pub fn draw_text_at_size(&mut self, pos: Point, text: &str, color: Color, size_px: f32) {
        let run = self.font.shape_at(text, size_px);
        self.canvas
            .draw_text_run(pos, &run, color, self.font.fonts());
    }

    /// Draw an already shaped `run`, its line top-left at `pos`.
    pub fn draw_run(&mut self, pos: Point, run: &crate::text::TextRun, color: Color) {
        self.canvas
            .draw_text_run(pos, run, color, self.font.fonts());
    }

    /// Advance width of `text` in pixels at the layout font size.
    pub fn measure(&mut self, text: &str) -> f32 {
        self.font.measure(text)
    }

    /// Line height in pixels at the layout font size.
    pub fn line_height(&self) -> f32 {
        self.font.line_height()
    }

    /// Re-borrow as a shorter-lived `RenderCtx`. Allows passing `cx` to child
    /// widgets when the parent still needs access afterward (split borrow).
    #[inline]
    pub fn reborrow(&mut self) -> RenderCtx<'_> {
        RenderCtx {
            canvas: self.canvas,
            font: self.font,
            theme: self.theme,
            cull_margin: self.cull_margin,
        }
    }
}
