// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting a `TextEdit`'s text: the placeholder, the selection, the lines,
//! the input method's composition with its underline, and the caret.

extern crate alloc;

use super::View;
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;
use crate::widgets::text_edit::{inner, TextEdit, PADDING};

impl TextEdit {
    /// Placeholder or text, selection, composition and caret.
    pub(in crate::widgets) fn paint_text(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let text = self.text.get().clone();
        let focused = self.focused.get();
        if text.is_empty() && !focused && self.preedit.is_none() {
            self.paint_placeholder(b, cx);
            self.caret_area.set(None);
            return;
        }
        let editor = self.editor.borrow();
        let cursor = editor.cursor;
        let preedit = self.preedit.as_ref().map(|(p, _)| (p.as_str(), cursor));
        let width = inner(b.w, self.pad_x.get());
        let mut view = View::build(&text, preedit, &self.look, cx.font, width);
        let caret = match (&view.preedit, &self.preedit) {
            // The caret sits in the composition, after its cursor.
            (Some(range), Some((_, c))) => {
                let end = c.map_or(range.len(), |c| c.1.min(range.len()));
                view.display_caret(range.start + end)
            }
            _ => view.caret(cursor),
        };
        view.scroll = self.view.borrow().scroll;
        let room = (width, (b.h - PADDING * 2.0).max(0.0));
        view.reveal(caret, room, self.look.multiline);
        let top = self.top(b, view.line_height());
        let origin = Point::new(
            b.x + self.pad_x.get() - view.scroll.x,
            b.y + top - view.scroll.y,
        );
        let lh = view.line_height();
        if focused && editor.has_selection() {
            let fill = cx.theme.accent().with_alpha(90);
            for (row, x0, x1) in view.spans(editor.selection()) {
                let r = Rect::new(origin.x + x0, origin.y + row as f32 * lh, x1 - x0, lh);
                cx.canvas.fill_rect(r, fill);
            }
        }
        let color = cx.theme.text_primary();
        for (row, line) in view.layout.lines.iter().enumerate() {
            let at = Point::new(origin.x + view.line_x[row], origin.y + row as f32 * lh);
            cx.draw_run(at, &line.run, color);
        }
        // Underline the composition, piece by piece where directions mix.
        for (row, x0, x1) in view.composition_spans() {
            let y = origin.y + (row as f32 + 1.0) * lh - 1.0;
            let (a, b) = (Point::new(origin.x + x0, y), Point::new(origin.x + x1, y));
            cx.canvas.draw_line(a, b, color);
        }
        let screen = caret.offset(origin.x, origin.y);
        if focused {
            cx.canvas.draw_line(
                Point::new(screen.x, screen.y + 1.0),
                Point::new(screen.x, screen.y + screen.h - 2.0),
                color,
            );
        }
        self.caret_area.set(focused.then_some(screen));
        drop(editor);
        *self.view.borrow_mut() = view;
    }

    /// The hint of an empty field, at the side its direction starts from.
    fn paint_placeholder(&self, b: Rect, cx: &mut RenderCtx<'_>) {
        let hint = self.placeholder.get();
        if hint.is_empty() {
            return;
        }
        let run = cx.font.fonts().shape_directed(
            &hint,
            cx.font.font_id(),
            cx.font.size_px(),
            0.0,
            self.look.style.direction,
        );
        let color = cx.theme.text_secondary();
        let top = self.top(b, run.line_height);
        let pad = self.pad_x.get();
        let x = if run.is_rtl() {
            (b.w - pad - run.width).max(pad)
        } else {
            pad
        };
        cx.draw_run(Point::new(b.x + x, b.y + top), &run, color);
    }
}
