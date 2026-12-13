// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tables: columns as wide as their widest cell (up to a cap, past which cells
//! wrap), the header row in bold on a tinted band, cells aligned as the
//! table says. A table wider than the document scrolls sideways.

extern crate alloc;
use alloc::vec::Vec;

use super::parse::ColumnAlign;
use crate::canvas::Paint;
use crate::layout::{Point, Rect, Size};
use crate::render_ctx::RenderCtx;
use crate::text::Fonts;
use crate::widgets::text::paragraph::Paragraph;
use crate::widgets::text::TextSpan;

/// Padding inside a cell: horizontal, vertical.
const CELL_PAD: (f32, f32) = (8.0, 5.0);
/// Widest a column grows before its cells wrap.
const MAX_COLUMN: f32 = 360.0;
const LINE_SPACING: f32 = 2.0;

/// A laid-out table, relative to its top-left.
#[derive(Clone, Debug)]
pub(crate) struct TableLayout {
    /// `cells[row][column]`, each relative to its cell's content box.
    pub cells: Vec<Vec<Paragraph>>,
    pub col_x: Vec<f32>,
    pub col_w: Vec<f32>,
    pub row_y: Vec<f32>,
    pub row_h: Vec<f32>,
    /// Width of all columns (more than the block's width: it scrolls).
    pub content_w: f32,
}

impl TableLayout {
    pub(crate) fn new(rows: &[Vec<Vec<TextSpan>>], px: f32, fonts: &Fonts) -> Self {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let bold = |spans: &[TextSpan]| -> Vec<TextSpan> {
            spans
                .iter()
                .cloned()
                .map(|mut s| {
                    s.bold = true;
                    s
                })
                .collect()
        };
        let cell = |r: usize, c: usize| -> Vec<TextSpan> {
            let spans = rows[r].get(c).map_or(&[][..], Vec::as_slice);
            if r == 0 {
                bold(spans)
            } else {
                spans.to_vec()
            }
        };
        let mut col_w = alloc::vec![0.0f32; columns];
        for r in 0..rows.len() {
            for (c, w) in col_w.iter_mut().enumerate() {
                let natural = Paragraph::new(&cell(r, c), f32::INFINITY, LINE_SPACING, px, fonts);
                *w = w.max(natural.size.w.min(MAX_COLUMN));
            }
        }
        let mut col_x = Vec::with_capacity(columns);
        let mut x = 0.0;
        for w in &col_w {
            col_x.push(x);
            x += w + CELL_PAD.0 * 2.0;
        }
        let (mut cells, mut row_y, mut row_h) = (Vec::new(), Vec::new(), Vec::new());
        let mut y = 0.0;
        for r in 0..rows.len() {
            let row: Vec<Paragraph> = (0..columns)
                .map(|c| Paragraph::new(&cell(r, c), col_w[c], LINE_SPACING, px, fonts))
                .collect();
            let tallest = row
                .iter()
                .map(|p| p.size.h)
                .fold(fonts_line(px, fonts), f32::max);
            row_y.push(y);
            row_h.push(tallest + CELL_PAD.1 * 2.0);
            y += tallest + CELL_PAD.1 * 2.0;
            cells.push(row);
        }
        Self {
            cells,
            col_x,
            col_w,
            row_y,
            row_h,
            content_w: x,
        }
    }

    pub(crate) fn size(&self) -> Size {
        let h = self
            .row_y
            .last()
            .zip(self.row_h.last())
            .map_or(0.0, |(y, h)| y + h);
        Size::new(self.content_w, h)
    }

    /// Where cell (`r`, `c`)'s text starts, relative to the table.
    pub(crate) fn cell_origin(&self, r: usize, c: usize, align: ColumnAlign) -> Point {
        let free = self.col_w[c] - self.cells[r][c].size.w;
        let shift = match align {
            ColumnAlign::Center => free / 2.0,
            ColumnAlign::Right => free,
            _ => 0.0,
        };
        Point::new(
            self.col_x[c] + CELL_PAD.0 + shift.max(0.0),
            self.row_y[r] + CELL_PAD.1,
        )
    }

    /// Paints with the table's top-left at `origin` (already shifted by the
    /// sideways scroll).
    pub(crate) fn paint(
        &self,
        rows: &[Vec<Vec<TextSpan>>],
        align: &[ColumnAlign],
        origin: Point,
        cx: &mut RenderCtx<'_>,
    ) {
        let theme = cx.theme;
        let size = self.size();
        if let Some(&h) = self.row_h.first() {
            let band = Rect::new(origin.x, origin.y, size.w, h);
            cx.canvas.fill_rect(band, theme.button_normal());
        }
        for (r, row) in self.cells.iter().enumerate() {
            for (c, para) in row.iter().enumerate() {
                let spans = rows[r].get(c).map_or(&[][..], Vec::as_slice);
                let a = align.get(c).copied().unwrap_or(ColumnAlign::None);
                let at = self.cell_origin(r, c, a);
                let at = Point::new(origin.x + at.x, origin.y + at.y);
                para.paint(spans, at, theme.text_primary(), true, cx);
            }
        }
        let border = Paint::from(theme.border());
        let outer = Rect::new(origin.x, origin.y, size.w, size.h);
        cx.canvas
            .stroke_round_rect(outer, Default::default(), 1.0, &border);
        for &y in self.row_y.iter().skip(1) {
            let (a, b) = (
                Point::new(outer.x, origin.y + y),
                Point::new(outer.x + outer.w, origin.y + y),
            );
            cx.canvas.draw_line(a, b, theme.border());
        }
        for &x in self.col_x.iter().skip(1) {
            let (a, b) = (
                Point::new(origin.x + x, outer.y),
                Point::new(origin.x + x, outer.y + outer.h),
            );
            cx.canvas.draw_line(a, b, theme.border());
        }
    }

    /// The link span under `pos` (table-relative, scroll applied).
    pub(crate) fn link_at<'a>(
        &self,
        rows: &'a [Vec<Vec<TextSpan>>],
        align: &[ColumnAlign],
        pos: Point,
    ) -> Option<&'a str> {
        for (r, row) in self.cells.iter().enumerate() {
            for (c, para) in row.iter().enumerate() {
                let a = align.get(c).copied().unwrap_or(ColumnAlign::None);
                let spans = rows[r].get(c).map_or(&[][..], Vec::as_slice);
                if let Some(url) = para.link_at(spans, self.cell_origin(r, c, a), pos) {
                    return Some(url);
                }
            }
        }
        None
    }
}

fn fonts_line(px: f32, fonts: &Fonts) -> f32 {
    fonts.line_height(crate::text::FontId::UI, px)
}
