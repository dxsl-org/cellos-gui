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
}

impl<'a> RenderCtx<'a> {
    /// Draw using the same font and size as layout.
    pub fn draw_text(&mut self, pos: Point, text: &str, color: Color) {
        let px = self.font.size_px();
        self.canvas
            .draw_text(pos, text, px, color, self.font.font());
    }

    /// Draw text at `size_px` instead of the layout font size.
    pub fn draw_text_at_size(&mut self, pos: Point, text: &str, color: Color, size_px: f32) {
        self.canvas
            .draw_text(pos, text, size_px, color, self.font.font());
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
        }
    }
}
