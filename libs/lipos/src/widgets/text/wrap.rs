// SPDX-License-Identifier: MIT OR Apache-2.0
//! Word wrapping of `TextSpan`s, and painting / hit-testing of the result.
//!
//! Positions are relative to the text's own top-left, so a wrapped block can be
//! cached and drawn wherever its parent (or a scroll offset) puts it. Words
//! refer to their span by index and byte range instead of copying text.

extern crate alloc;
use alloc::vec::Vec;

use super::span::TextSpan;
use crate::canvas::Color;
use crate::font_context::FontContext;
use crate::layout::{Point, Rect, Size};
use crate::render_ctx::RenderCtx;
use crate::text::FontId;
use lipos_text::font_atlas::MAX_FONT_PX;

/// One placed word: `spans[span].text[start..end]` at `rect`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Word {
    pub span: u32,
    pub start: u32,
    pub end: u32,
    pub rect: Rect,
    pub size_px: f32,
    pub font: FontId,
}

/// Wrapped text: its words and the size they cover.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Wrapped {
    pub words: Vec<Word>,
    pub size: Size,
}

/// A size the font can draw: `requested`, clamped to `(0, MAX_FONT_PX]`;
/// `fallback` when it is not a finite positive number.
pub(crate) fn font_px(requested: f32, fallback: f32) -> f32 {
    if requested.is_finite() && requested > 0.0 {
        requested.min(MAX_FONT_PX)
    } else {
        fallback.clamp(1.0, MAX_FONT_PX)
    }
}

/// Break `spans` into rows no wider than `max_w` (a word wider than the row
/// keeps a row of its own). Spaces separate words, `\n` starts a new row.
/// Linear in the text length.
pub(crate) fn wrap(
    spans: &[TextSpan],
    max_w: f32,
    line_spacing: f32,
    base_px: f32,
    font: &mut FontContext,
) -> Wrapped {
    let base_px = font_px(base_px, font.size_px());
    let mut words = Vec::new();
    let (mut x, mut y, mut widest) = (0.0f32, 0.0f32, 0.0f32);
    let fonts = font.fonts();
    let mut row_h = fonts.line_height(FontId::UI, base_px);
    for (index, span) in spans.iter().enumerate() {
        let size_px = font_px(span.size_px.unwrap_or(base_px), base_px);
        let face = span.font();
        let line_h = fonts.line_height(face, size_px);
        let space_w = fonts.measure(" ", face, size_px);
        let bytes = span.text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b' ' => {
                    x += space_w;
                    i += 1;
                }
                b'\n' => {
                    (x, y, row_h) = (0.0, y + row_h + line_spacing, line_h);
                    i += 1;
                }
                _ => {
                    let start = i;
                    while i < bytes.len() && !matches!(bytes[i], b' ' | b'\n') {
                        i += 1;
                    }
                    let w = fonts.measure(&span.text[start..i], face, size_px);
                    if x > 0.0 && x + w > max_w {
                        (x, y, row_h) = (0.0, y + row_h + line_spacing, line_h);
                    }
                    // A row is as tall as the tallest word placed on it.
                    row_h = row_h.max(line_h);
                    words.push(Word {
                        span: index as u32,
                        start: start as u32,
                        end: i as u32,
                        rect: Rect::new(x, y, w, line_h),
                        size_px,
                        font: face,
                    });
                    x += w;
                    widest = widest.max(x);
                }
            }
        }
    }
    let h = if words.is_empty() { 0.0 } else { y + row_h };
    Wrapped {
        words,
        size: Size::new(widest.min(max_w), h),
    }
}

/// Paint `words` with their top-left at `origin`. `fallback` colours spans
/// without their own; words outside the clip are skipped.
pub(crate) fn paint_words(
    words: &[Word],
    spans: &[TextSpan],
    origin: Point,
    fallback: Color,
    cx: &mut RenderCtx<'_>,
) {
    let clip = cx.canvas.clip_rect();
    for word in words {
        let rect = word.rect.offset(origin.x, origin.y);
        let Some(span) = spans.get(word.span as usize) else {
            continue;
        };
        // A chip reaches 2px past the word on each side.
        let chip = Rect::new(rect.x - 2.0, rect.y, rect.w + 4.0, rect.h);
        if clip.is_some_and(|clip| !chip.intersects(clip)) {
            continue;
        }
        // A range from an older wrap of changed spans is skipped, not sliced.
        let Some(text) = span.text.get(word.start as usize..word.end as usize) else {
            continue;
        };
        let color = span.color.unwrap_or(if span.link.is_some() {
            cx.theme.link()
        } else {
            fallback
        });
        let bg = span
            .bg_color
            .or_else(|| span.code.then(|| cx.theme.button_normal()));
        if let Some(bg) = bg {
            cx.canvas.fill_rect(chip, bg);
        }
        let run = cx.font.fonts().shape(text, word.font, word.size_px);
        cx.draw_run(rect.origin(), &run, color);
        if span.link.is_some() {
            let y = rect.y + rect.h - 1.0;
            cx.canvas
                .draw_line(Point::new(rect.x, y), Point::new(rect.x + rect.w, y), color);
        }
        if span.strike {
            let y = rect.y + libm::roundf(rect.h * 0.55);
            cx.canvas
                .draw_line(Point::new(rect.x, y), Point::new(rect.x + rect.w, y), color);
        }
    }
}
