// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawing a [`TableView`](super::TableView): the header, the rows in view
//! and the scroll bars.

use super::{TableView, BAR};
use crate::canvas::Radii;
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;

const CELL_PAD: f32 = 6.0;

pub(super) fn table<T: Clone + 'static>(t: &TableView<T>, cx: &mut RenderCtx<'_>) {
    let b = t.bounds;
    let theme = cx.theme;
    let body = t.body();
    let xs = t.column_xs();
    let line_h = cx.line_height();
    let text_y = |row_y: f32| row_y + (t.row_h - line_h) * 0.5;

    cx.canvas.fill_rect(b, theme.input_bg());
    cx.canvas
        .push_clip(Rect::new(b.x, b.y, body.w, b.h), Radii::ZERO);

    // Rows in view only.
    let rows = t.rows.get();
    let s = t.scroll.get();
    let first = (s.y / t.row_h) as usize;
    let shown = (body.h / t.row_h) as usize + 2;
    let current = *t.current.get();
    cx.canvas.push_clip(body, Radii::ZERO);
    for i in first..(first + shown).min(rows.len()) {
        let Some(row) = rows.get(i) else { continue };
        let y = body.y + i as f32 * t.row_h - s.y;
        let selected = i as i32 == current;
        if selected {
            let r = Rect::new(body.x, y, body.w, t.row_h);
            cx.canvas.fill_rect(r, theme.list_selected_bg());
        }
        let fg = if selected {
            theme.list_selected_fg()
        } else {
            theme.text_primary()
        };
        for (col, x) in t.columns.iter().zip(&xs) {
            let cell = Rect::new(*x, y, col.width.get(), t.row_h);
            cx.canvas.push_clip(cell, Radii::ZERO);
            cx.draw_text(Point::new(x + CELL_PAD, text_y(y)), &(col.cell)(&row), fg);
            cx.canvas.pop_clip();
        }
    }
    cx.canvas.pop_clip();

    // The header, over the rows' horizontal scrolling.
    let header = Rect::new(b.x, b.y, b.w, t.row_h);
    cx.canvas.fill_rect(header, theme.surface());
    for (i, (col, x)) in t.columns.iter().zip(&xs).enumerate() {
        let w = col.width.get();
        cx.canvas
            .push_clip(Rect::new(*x, b.y, w, t.row_h), Radii::ZERO);
        let mut title = col.title.clone();
        if let Some((c, ascending)) = t.sorted.get() {
            if c == i {
                title.push_str(if ascending { " ▲" } else { " ▼" });
            }
        }
        cx.draw_text(
            Point::new(x + CELL_PAD, text_y(b.y)),
            &title,
            theme.text_secondary(),
        );
        cx.canvas.pop_clip();
        let edge = x + w - 0.5;
        cx.canvas.draw_line(
            Point::new(edge, b.y + 4.0),
            Point::new(edge, b.y + t.row_h - 4.0),
            theme.divider(),
        );
    }
    cx.canvas.draw_line(
        Point::new(b.x, b.y + t.row_h - 0.5),
        Point::new(b.x + b.w, b.y + t.row_h - 0.5),
        theme.border(),
    );
    cx.canvas.pop_clip();

    // Scroll bars, when the content overflows.
    let thumb = theme.text_secondary().with_alpha(140);
    let total_h = rows.len() as f32 * t.row_h;
    if total_h > body.h && body.h > 0.0 {
        let h = (body.h * body.h / total_h).max(16.0).min(body.h);
        let y = body.y + (body.h - h) * s.y / (total_h - body.h);
        cx.canvas
            .fill_rect(Rect::new(b.x + b.w - BAR + 1.0, y, BAR - 2.0, h), thumb);
    }
    let total_w = t.content_w();
    if total_w > body.w && body.w > 0.0 {
        let w = (body.w * body.w / total_w).max(16.0).min(body.w);
        let x = body.x + (body.w - w) * s.x / (total_w - body.w);
        cx.canvas
            .fill_rect(Rect::new(x, b.y + b.h - BAR + 1.0, w, BAR - 2.0), thumb);
    }
    cx.canvas.stroke_round_rect(
        b,
        Radii::ZERO,
        1.0,
        &crate::canvas::Paint::from(theme.border()),
    );
}
