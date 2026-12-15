// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting a [`Paragraph`] and finding the link under a point.

extern crate alloc;
use super::paragraph::{Paragraph, PlacedRun};
use super::span::TextSpan;
use crate::canvas::Color;
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;

impl Paragraph {
    /// The box of `r` relative to the paragraph: its line's height, its
    /// shaped width.
    fn run_rect(&self, r: &PlacedRun) -> Rect {
        let line = &self.lines[r.line as usize];
        Rect::new(r.x, line.y, r.run.width, line.height)
    }

    /// Top of `r`'s own line box, its baseline `r.rise` above the line's.
    fn run_top(&self, r: &PlacedRun) -> f32 {
        let line = &self.lines[r.line as usize];
        line.y + line.ascent - r.run.ascent - r.rise
    }

    /// Paints with the top-left at `origin`; `fallback` colours spans without
    /// their own; `chips` puts code spans on a chip (not inside a code block).
    /// Runs outside the clip are skipped.
    pub(crate) fn paint(
        &self,
        spans: &[TextSpan],
        origin: Point,
        fallback: Color,
        chips: bool,
        cx: &mut RenderCtx<'_>,
    ) {
        let clip = cx.canvas.clip_rect();
        for r in &self.runs {
            let Some(span) = spans.get(r.span as usize) else {
                continue;
            };
            let rect = self.run_rect(r).offset(origin.x, origin.y);
            // A chip reaches 2px past the run on each side.
            let chip = Rect::new(rect.x - 2.0, rect.y, rect.w + 4.0, rect.h);
            if clip.is_some_and(|clip| !chip.intersects(clip)) {
                continue;
            }
            let color = span.color.unwrap_or(if span.link.is_some() {
                cx.theme.link()
            } else {
                fallback
            });
            let bg = span
                .bg_color
                .or_else(|| (chips && span.code).then(|| cx.theme.button_normal()));
            if let Some(bg) = bg {
                cx.canvas.fill_rect(chip, bg);
            }
            let top = origin.y + self.run_top(r);
            cx.draw_run(Point::new(rect.x, top), &r.run, color);
            let line = |cx: &mut RenderCtx<'_>, y: f32| {
                let (a, b) = (Point::new(rect.x, y), Point::new(rect.x + rect.w, y));
                cx.canvas.draw_line(a, b, color);
            };
            if span.link.is_some() {
                line(cx, top + r.run.line_height - 1.0);
            }
            if span.strike {
                line(cx, top + libm::roundf(r.run.line_height * 0.55));
            }
        }
    }

    /// The URL of the link span under `pos`, laid out at `origin`.
    pub(crate) fn link_at<'a>(
        &self,
        spans: &'a [TextSpan],
        origin: Point,
        pos: Point,
    ) -> Option<&'a str> {
        let r = self
            .runs
            .iter()
            .find(|r| self.run_rect(r).offset(origin.x, origin.y).contains(pos))?;
        spans.get(r.span as usize)?.link.as_deref()
    }
}
