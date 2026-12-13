// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting of a laid-out Markdown document.

use super::block_layout::{Body, LaidBlock, CODE_PAD};
use super::flatten::Piece;
use crate::canvas::Paint;
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;
use crate::widgets::text::wrap::paint_words;

/// Paint `blocks` laid out as `laid` inside `b`; blocks outside the clip are
/// skipped. `px` is the body text size (list bullets).
pub(super) fn paint_blocks(
    blocks: &[Piece],
    laid: &[LaidBlock],
    b: Rect,
    px: f32,
    cx: &mut RenderCtx<'_>,
) {
    let clip = cx.canvas.clip_rect();
    let theme = cx.theme;
    for (block, laid) in blocks.iter().zip(laid) {
        // A rule spans the whole width; its laid width is zero.
        let w = match laid.body {
            Body::Rule => b.w,
            _ => laid.size.w.min(b.w),
        };
        let rect = Rect::new(b.x, b.y + laid.y, w, laid.size.h);
        if clip.is_some_and(|clip| !rect.intersects(clip)) {
            continue;
        }
        match (&laid.body, block) {
            (Body::Heading { size_px }, Piece::Heading { text, .. }) => {
                cx.draw_text_at_size(rect.origin(), text, theme.text_primary(), *size_px);
            }
            (Body::Words { x, wrapped }, block) => {
                let (spans, color) = match block {
                    Piece::Paragraph { spans } => (spans, theme.text_primary()),
                    Piece::Quote { spans } => {
                        let bar = Rect::new(rect.x, rect.y, 3.0, rect.h);
                        cx.canvas.fill_rect(bar, theme.accent());
                        (spans, theme.text_secondary())
                    }
                    Piece::ListItem { spans, bullet, .. } => {
                        if let Some(bullet) = bullet {
                            let mut mark = [0u8; 4];
                            let pos = Point::new(rect.x + x - 10.0, rect.y + 2.0);
                            let mark = bullet.encode_utf8(&mut mark);
                            cx.draw_text_at_size(pos, mark, theme.text_secondary(), px);
                        }
                        (spans, theme.text_primary())
                    }
                    _ => continue,
                };
                let origin = Point::new(rect.x + x, rect.y);
                paint_words(&wrapped.words, spans, origin, color, cx);
            }
            (Body::Code { size_px, line_h }, Piece::Code { lines }) => {
                let shape = theme.shape();
                cx.canvas
                    .fill_round_rect(rect, shape.panel(), &Paint::from(theme.surface()));
                cx.canvas.stroke_round_rect(
                    rect,
                    shape.panel(),
                    shape.border_width,
                    &Paint::from(theme.border()),
                );
                // Only the lines inside the clip: a long listing costs what shows.
                let top = rect.y + CODE_PAD.1;
                let (first, last) = match clip {
                    Some(c) => (
                        // `as usize` truncates: floor for these non-negative values.
                        ((c.y - top) / line_h).max(0.0) as usize,
                        ((c.y + c.h - top) / line_h).max(0.0) as usize + 1,
                    ),
                    None => (0, lines.len()),
                };
                let shown = lines.iter().enumerate().take(last).skip(first);
                for (i, line) in shown {
                    let y = top + i as f32 * line_h;
                    let pos = Point::new(rect.x + CODE_PAD.0, y);
                    cx.draw_text_at_size(pos, line, theme.text_primary(), *size_px);
                }
            }
            (Body::Rule, _) => {
                let y = rect.y + 6.0;
                let (a, z) = (Point::new(b.x, y), Point::new(b.x + b.w, y));
                cx.canvas.draw_line(a, z, theme.divider());
            }
            _ => {}
        }
    }
}
