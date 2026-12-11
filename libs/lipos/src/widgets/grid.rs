// SPDX-License-Identifier: MIT OR Apache-2.0
//! Grid — children in rows and columns that line up, cells spanning
//! several of either.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use super::grid_tracks::{sizes, starts, total, Span};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size, UNBOUNDED};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;

struct Cell {
    row: usize,
    col: usize,
    rows: usize,
    cols: usize,
    node: Box<dyn Node>,
}

/// Children placed in rows and columns: each column is as wide as its widest
/// cell and each row as tall as its tallest, so labels and fields line up. A
/// cell can span rows and columns. Cells fill their width and sit centred
/// in their row's height. With [`stretch_column`](Self::stretch_column) and
/// a `fill` width, one column takes the room left over.
///
/// ```
/// use lipos::prelude::*;
///
/// let form = Grid::new()
///     .gap(8.0)
///     .stretch_column(1)
///     .width(Length::Fill)
///     .cell(0, 0, Text::new("Name"))
///     .cell(0, 1, TextEdit::new(Signal::new(String::new())))
///     .cell_spanning(1, 0, 1, 2, Button::new("Save"));
/// # let _ = form;
/// ```
pub struct Grid {
    cells: Vec<Cell>,
    gap: f32,
    stretch: Option<usize>,
    width: Length,
    bounds: Rect,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    /// An empty grid, 4 px between cells.
    pub fn new() -> Self {
        Self {
            cells: Vec::new(),
            gap: 4.0,
            stretch: None,
            width: Length::Shrink,
            bounds: Rect::ZERO,
        }
    }

    /// Room between rows and between columns.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// The column (from 0) that takes the room left in the grid's width.
    pub fn stretch_column(mut self, column: usize) -> Self {
        self.stretch = Some(column);
        self
    }

    /// The grid's width (default: its columns'); `fill` with a stretching
    /// column makes forms span their parent.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// `child` in row `row`, column `col` (from 0).
    pub fn cell(self, row: usize, col: usize, child: impl IntoNode) -> Self {
        self.cell_spanning(row, col, 1, 1, child)
    }

    /// `child` from row `row`, column `col`, over `rows` rows and `cols`
    /// columns (each at least 1).
    pub fn cell_spanning(
        mut self,
        row: usize,
        col: usize,
        rows: usize,
        cols: usize,
        child: impl IntoNode,
    ) -> Self {
        self.cells.push(Cell {
            row,
            col,
            rows: rows.max(1),
            cols: cols.max(1),
            node: child.into_node(),
        });
        self
    }

    fn counts(&self) -> (usize, usize) {
        self.cells.iter().fold((0, 0), |(r, c), cell| {
            (r.max(cell.row + cell.rows), c.max(cell.col + cell.cols))
        })
    }
}

impl Node for Grid {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let (rows, cols) = self.counts();
        let loose = Constraints::new(Point::ZERO, Size::new(UNBOUNDED, UNBOUNDED));
        let wants: Vec<Size> = self
            .cells
            .iter_mut()
            .map(|c| c.node.measure(loose, cx))
            .collect();
        let span = |start, len, want| Span { start, len, want };
        let col_cells: Vec<Span> = self
            .cells
            .iter()
            .zip(&wants)
            .map(|(c, w)| span(c.col, c.cols, w.w))
            .collect();
        let row_cells: Vec<Span> = self
            .cells
            .iter()
            .zip(&wants)
            .map(|(c, w)| span(c.row, c.rows, w.h))
            .collect();
        let natural_w = total(&sizes(cols, self.gap, &col_cells, None, 0.0), self.gap);
        let width = self.width.resolve(constraints.max.w, natural_w);
        let col_w = sizes(cols, self.gap, &col_cells, self.stretch, width);
        let row_h = sizes(rows, self.gap, &row_cells, None, 0.0);
        let origin = constraints.origin;
        let (xs, ys) = (
            starts(origin.x, &col_w, self.gap),
            starts(origin.y, &row_h, self.gap),
        );
        let extent = |tracks: &[f32], start: usize, len: usize| {
            total(&tracks[start..(start + len).min(tracks.len())], self.gap)
        };
        for (cell, want) in self.cells.iter_mut().zip(&wants) {
            let w = extent(&col_w, cell.col, cell.cols);
            let h = extent(&row_h, cell.row, cell.rows);
            let cell_h = want.h.min(h);
            let at = Point::new(xs[cell.col], ys[cell.row] + (h - cell_h) * 0.5);
            let mut c = Constraints::new(at, Size::new(w, cell_h));
            c.min.w = w;
            cell.node.layout(c, cx);
        }
        let size = constraints.constrain(Size::new(
            total(&col_w, self.gap).max(width.min(UNBOUNDED)),
            total(&row_h, self.gap),
        ));
        self.bounds = Rect::from_origin_size(origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        crate::node::paint_children(self.cells.iter().map(|c| &*c.node), cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        crate::node::event_children(self.cells.iter_mut().map(|c| &mut *c.node), event, cx)
    }

    fn child_count(&self) -> usize {
        self.cells.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.cells.get(index).map(|c| &*c.node)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.cells.get_mut(index).map(|c| &mut *c.node)
    }
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
