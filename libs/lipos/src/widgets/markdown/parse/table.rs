// SPDX-License-Identifier: MIT OR Apache-2.0
//! GFM tables: the delimiter row and cell splitting.

extern crate alloc;
use alloc::{string::String, vec::Vec};

use super::footnote::Refs;
use super::{inline::parse_inlines_with, ColumnAlign, MAX_TABLE_COLUMNS};
use crate::widgets::text::TextSpan;

/// The column alignments of a delimiter row (`| :-- | :-: | --: |`); `None`
/// unless it has a pipe, every cell has a `-`, and there are at most
/// `MAX_TABLE_COLUMNS` columns.
pub(super) fn delimiter_row(s: &str) -> Option<Vec<ColumnAlign>> {
    let mut cols = Vec::new();
    let (mut pipe, mut hyphen) = (false, false);
    let mut cells = s.trim_matches([' ', '\t']);
    if let Some(rest) = cells.strip_prefix('|') {
        cells = rest;
        pipe = true;
    }
    if let Some(rest) = cells.strip_suffix('|') {
        cells = rest;
        pipe = true;
    }
    for cell in cells.split('|') {
        pipe |= !cols.is_empty();
        let cell = cell.trim_matches([' ', '\t']);
        let (left, cell) = match cell.strip_prefix(':') {
            Some(rest) => (true, rest),
            None => (false, cell),
        };
        let (right, cell) = match cell.strip_suffix(':') {
            Some(rest) => (true, rest),
            None => (false, cell),
        };
        if cell.is_empty() || !cell.bytes().all(|b| b == b'-') {
            return None;
        }
        hyphen = true;
        cols.push(match (left, right) {
            (true, true) => ColumnAlign::Center,
            (true, false) => ColumnAlign::Left,
            (false, true) => ColumnAlign::Right,
            (false, false) => ColumnAlign::None,
        });
        if cols.len() > MAX_TABLE_COLUMNS {
            return None;
        }
    }
    (pipe && hyphen).then_some(cols)
}

/// The cells of a row, outer pipes dropped; `\|` stays escaped for the
/// inline parser, which reads it as `|`.
fn split_row(row: &str) -> impl Iterator<Item = &str> {
    let mut row = row.trim_matches([' ', '\t']);
    row = row.strip_prefix('|').unwrap_or(row);
    if row.ends_with('|') && !row.ends_with("\\|") {
        row = &row[..row.len() - 1];
    }
    let bytes = row.as_bytes();
    let (mut start, mut i, mut done) = (0, 0, row.is_empty());
    core::iter::from_fn(move || {
        if done {
            return None;
        }
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'|' => {
                    let cell = &row[start..i];
                    i += 1;
                    start = i;
                    return Some(cell);
                }
                _ => i += 1,
            }
        }
        done = true;
        Some(&row[start.min(row.len())..])
    })
}

/// Cells of a header row.
pub(super) fn cell_count(row: &str) -> usize {
    split_row(row).count()
}

/// A row's cells parsed into spans, padded or cut to `columns` cells.
pub(super) fn row_cells(row: &str, columns: usize, refs: &mut Refs) -> Vec<Vec<TextSpan>> {
    let mut cells: Vec<Vec<TextSpan>> = split_row(row)
        .take(columns)
        .map(|cell| parse_inlines_with(&unescape_pipes(cell.trim_matches([' ', '\t'])), refs))
        .collect();
    cells.resize_with(columns, Vec::new);
    cells
}

fn unescape_pipes(cell: &str) -> String {
    cell.replace("\\|", "|")
}
