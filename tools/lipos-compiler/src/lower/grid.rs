// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Grid { Row { a b } Row { c { colspan: 2; } } }`: each cell becomes
//! `.cell_spanning(row, col, rows, cols, cell)`. Cells take the next free
//! column of their row; `colspan` / `rowspan` (whole numbers) make a cell
//! cover more, and later rows skip the columns it covers.

use super::Lower;
use crate::syntax::ast::{Binding, Element, ExprKind, Node};

const SPANS: &[&str] = &["colspan", "rowspan"];

impl Lower<'_> {
    /// A span written as a whole number of at least 1.
    fn span(&mut self, b: Option<&Binding>) -> usize {
        let Some(b) = b else { return 1 };
        match b.value.kind {
            ExprKind::Int(n) if n >= 1 => n as usize,
            _ => {
                self.error(
                    b.value.span.clone(),
                    format!(
                        "`{}` is a whole number of 1 or more, written out",
                        b.name.text
                    ),
                );
                1
            }
        }
    }

    /// The `.cell_spanning(..)` calls of `grid`.
    pub(super) fn grid_cells(&mut self, grid: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        // Columns of later rows already covered by a `rowspan`.
        let mut taken: Vec<Vec<usize>> = Vec::new();
        for (r, node) in grid.children.iter().enumerate() {
            let Node::Element(row) = node else {
                self.error(
                    node.span(),
                    "a `Grid` holds `Row { .. }` elements, one per row",
                );
                continue;
            };
            if row.name.text != "Row" || row.id.is_some() || !row.bindings.is_empty() {
                self.error(
                    row.name.span.clone(),
                    "a `Grid` holds `Row { .. }` elements, one per row, with only cells inside",
                );
                continue;
            }
            let mut col = 0;
            for cell in &row.children {
                let Node::Element(cell) = cell else {
                    self.error(
                        cell.span(),
                        "a grid row\x27s cells are written out one by one",
                    );
                    continue;
                };
                while taken.get(r).is_some_and(|t| t.contains(&col)) {
                    col += 1;
                }
                let find = |name| cell.bindings.iter().find(|b| b.name.text == name);
                let cols = self.span(find("colspan"));
                let rows = self.span(find("rowspan"));
                for later in r + 1..r + rows {
                    if taken.len() <= later {
                        taken.resize(later + 1, Vec::new());
                    }
                    taken[later].extend(col..col + cols);
                }
                let mut plain = cell.clone();
                plain
                    .bindings
                    .retain(|b| !SPANS.contains(&b.name.text.as_str()));
                let code = self.element(&plain, false).code;
                calls.push(format!(
                    ".cell_spanning({r}, {col}, {rows}, {cols}, {code})"
                ));
                col += cols;
            }
        }
        calls
    }
}
