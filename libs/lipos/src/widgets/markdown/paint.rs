// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting of a laid-out Markdown document.

extern crate alloc;
use alloc::format;

use super::block_layout::{Body, LaidBlock, CODE_PAD, MARKER_GAP, QUOTE_INDENT};
use super::flatten::{Marker, Piece};
use crate::canvas::{Paint, Radii};
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;

/// Side of a task box, pixels.
const TASK_BOX: f32 = 12.0;
/// Copy button of a code block: its label and size.
pub(super) const COPY_LABEL: &str = "Copy";

/// Where a code block's copy button sits, for a block at `rect`.
pub(super) fn copy_button(rect: Rect, px: f32) -> Rect {
    let (w, h) = (px * 3.2, px * 1.5);
    Rect::new(rect.x + rect.w - w - 6.0, rect.y + 6.0, w, h)
}

/// Paint `blocks` laid out as `laid` inside `b`; blocks outside the clip are
/// skipped. `px` is the body text size (list markers); `copy` draws a copy
/// button on code blocks.
pub(super) fn paint_blocks(
    blocks: &[Piece],
    laid: &[LaidBlock],
    b: Rect,
    px: f32,
    copy: bool,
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
            (Body::Text { x, para }, piece) => {
                let (spans, color) = match piece {
                    Piece::Heading { spans, .. } | Piece::Paragraph { spans } => {
                        (spans, theme.text_primary())
                    }
                    Piece::Quote { depth, spans } => {
                        for d in 0..*depth {
                            let bar_x = rect.x + f32::from(d) * QUOTE_INDENT;
                            cx.canvas
                                .fill_rect(Rect::new(bar_x, rect.y, 3.0, rect.h), theme.accent());
                        }
                        (spans, theme.text_secondary())
                    }
                    Piece::ListItem {
                        marker,
                        spans,
                        indent,
                        ..
                    } => {
                        let level = *indent;
                        paint_marker(*marker, level, Point::new(rect.x + x, rect.y), px, cx);
                        (spans, theme.text_primary())
                    }
                    _ => continue,
                };
                para.paint(spans, Point::new(rect.x + x, rect.y), color, true, cx);
            }
            (Body::Code { para, spans, .. }, Piece::Code { .. }) => {
                let shape = theme.shape();
                cx.canvas
                    .fill_round_rect(rect, shape.panel(), &Paint::from(theme.surface()));
                cx.canvas.stroke_round_rect(
                    rect,
                    shape.panel(),
                    shape.border_width,
                    &Paint::from(theme.border()),
                );
                cx.canvas.push_clip(rect, shape.panel());
                let origin = Point::new(rect.x + CODE_PAD.0 - laid.scroll_x, rect.y + CODE_PAD.1);
                para.paint(spans, origin, theme.text_primary(), false, cx);
                if copy {
                    let button = copy_button(rect, px);
                    cx.canvas.fill_round_rect(
                        button,
                        shape.control(),
                        &Paint::from(theme.button_normal()),
                    );
                    let label_w = cx.font.measure_at(COPY_LABEL, px * 0.85);
                    let at = Point::new(button.x + (button.w - label_w) / 2.0, button.y + px * 0.2);
                    cx.draw_text_at_size(at, COPY_LABEL, theme.text_secondary(), px * 0.85);
                }
                cx.canvas.pop_clip();
            }
            (Body::Table(table), Piece::Table { rows, align }) => {
                cx.canvas.push_clip(rect, Radii::ZERO);
                table.paint(rows, align, Point::new(rect.x - laid.scroll_x, rect.y), cx);
                cx.canvas.pop_clip();
            }
            (Body::Image { bitmap, alt }, Piece::Image { alt: text, .. }) => match bitmap {
                Some(bitmap) => cx.canvas.draw_bitmap(rect, bitmap),
                None => {
                    let shape = theme.shape();
                    let border = Paint::from(theme.border());
                    cx.canvas
                        .stroke_round_rect(rect, shape.control(), shape.border_width, &border);
                    let spans = [crate::widgets::text::TextSpan::italic(text.clone())];
                    let at = Point::new(rect.x + 8.0, rect.y + 8.0);
                    alt.paint(&spans, at, theme.text_secondary(), true, cx);
                }
            },
            (Body::Rule, _) => {
                let y = rect.y + 6.0;
                let (a, z) = (Point::new(b.x, y), Point::new(b.x + b.w, y));
                cx.canvas.draw_line(a, z, theme.divider());
            }
            _ => {}
        }
    }
}

/// A list marker left of the item's text, which starts at `text`.
fn paint_marker(marker: Marker, level: u8, text: Point, px: f32, cx: &mut RenderCtx<'_>) {
    let theme = cx.theme;
    let line_h = cx.font.line_height_at(px);
    match marker {
        Marker::None => {}
        Marker::Bullet => {
            let mark = ["•", "◦", "▪"][usize::from(level).min(2)];
            let w = cx.font.measure_at(mark, px);
            let at = Point::new(text.x - w - 6.0, text.y);
            cx.draw_text_at_size(at, mark, theme.text_secondary(), px);
        }
        Marker::Number(n) => {
            let label = format!("{n}.");
            let w = cx.font.measure_at(&label, px);
            let at = Point::new(text.x - w - MARKER_GAP, text.y);
            cx.draw_text_at_size(at, &label, theme.text_secondary(), px);
        }
        Marker::Task(done) => {
            let r = Rect::new(
                text.x - TASK_BOX - 6.0,
                text.y + (line_h - TASK_BOX) / 2.0,
                TASK_BOX,
                TASK_BOX,
            );
            let shape = theme.shape();
            if done {
                cx.canvas
                    .fill_round_rect(r, shape.control(), &Paint::from(theme.accent()));
                let (a, m, z) = (
                    Point::new(r.x + 2.5, r.y + 6.5),
                    Point::new(r.x + 5.0, r.y + 9.0),
                    Point::new(r.x + 9.5, r.y + 3.5),
                );
                cx.canvas.stroke_line(a, m, 1.6, theme.bg());
                cx.canvas.stroke_line(m, z, 1.6, theme.bg());
            } else {
                let border = Paint::from(theme.border());
                cx.canvas.stroke_round_rect(
                    r,
                    shape.control(),
                    shape.border_width.max(1.0),
                    &border,
                );
            }
        }
    }
}
