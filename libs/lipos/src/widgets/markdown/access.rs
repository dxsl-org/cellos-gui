// SPDX-License-Identifier: MIT OR Apache-2.0
//! A Markdown document's blocks as accessibility parts, so a reader can
//! move by heading, paragraph, list item and code block.

extern crate alloc;
use alloc::{string::String, vec::Vec};

use super::doc::Doc;
use super::flatten::{Marker, Piece};
use crate::access::{AccessNode, AccessRole};
use crate::layout::Rect;
use crate::widgets::text::TextSpan;

/// One part per laid-out block, in reading order, placed as painted in `b`.
pub(super) fn blocks(doc: &Doc, b: Rect) -> Vec<AccessNode> {
    doc.pieces
        .iter()
        .zip(&doc.laid)
        .map(|(piece, laid)| {
            let mut part = describe(piece);
            part.bounds = Rect::new(b.x, b.y + laid.y, laid.size.w.min(b.w), laid.size.h);
            part
        })
        .collect()
}

fn describe(piece: &Piece) -> AccessNode {
    match piece {
        Piece::Heading { level, spans } => {
            let mut node = AccessNode::new(AccessRole::Heading, spoken(spans));
            node.level = *level;
            node
        }
        Piece::Paragraph { spans } | Piece::Quote { spans, .. } => {
            AccessNode::new(AccessRole::Paragraph, spoken(spans))
        }
        Piece::ListItem { marker, spans, .. } => {
            let mut node = AccessNode::new(AccessRole::ListItem, spoken(spans));
            if let Marker::Task(done) = marker {
                node.checked = Some(*done);
            }
            node
        }
        Piece::Code { text, .. } => AccessNode::new(AccessRole::Code, text.trim_end_matches('\n')),
        Piece::Table { rows, .. } => AccessNode::new(AccessRole::Table, table_text(rows)),
        Piece::Image { alt, .. } => AccessNode::new(AccessRole::Image, alt.clone()),
        Piece::Rule => AccessNode::new(AccessRole::Separator, ""),
        Piece::Footnotes => AccessNode::new(AccessRole::Separator, "Footnotes"),
    }
}

/// The text of `spans` as a reader says it: a footnote reference as
/// "footnote 1", a note's back link as "Back to reference 1".
fn spoken(spans: &[TextSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        let link = span.link.as_deref().unwrap_or("");
        if let Some(n) = link.strip_prefix("#fn-").filter(|_| span.superscript) {
            out.push_str("footnote ");
            out.push_str(n);
        } else if let Some(n) = link.strip_prefix("#fnref-").filter(|_| span.text == "↩") {
            out.push_str("Back to reference ");
            out.push_str(n);
        } else if span.superscript && span.text == "\u{a0}" {
            // What sets a reference apart from the word before it.
            out.push(' ');
        } else {
            out.push_str(&span.text);
        }
    }
    out
}

/// A row per line, cells apart by tabs.
fn table_text(rows: &[Vec<Vec<TextSpan>>]) -> String {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (j, cell) in row.iter().enumerate() {
            if j > 0 {
                out.push('\t');
            }
            out.push_str(&spoken(cell));
        }
    }
    out
}
