// SPDX-License-Identifier: MIT OR Apache-2.0
//! The block tree flattened into the pieces the widget lays out one by one:
//! headings, paragraphs, list items (bullet, number or task box), quotes,
//! code, tables, block images and rules. Blocks nested in a quote or item keep
//! their own look; HTML shows as code. Footnote definitions show in the
//! footnote section at the end (`notes`), not where they are written.

extern crate alloc;
use alloc::{string::String, vec::Vec};

use super::parse::{Block, BlockKind, ColumnAlign};
use crate::widgets::text::TextSpan;

mod notes;
mod section;

pub(crate) use notes::{BlockEdit, Footnotes};

/// Deepest list indent drawn; deeper items draw at this level.
pub(crate) const MAX_LIST_INDENT: u8 = 16;
/// Deepest quote nesting drawn with its own bar.
const MAX_QUOTE_DEPTH: u8 = 8;

/// What leads a list item's first line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Marker {
    /// A later block of an item: no marker.
    None,
    Bullet,
    Number(u32),
    /// A task box, checked or not.
    Task(bool),
}

/// One laid-out unit of the document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Heading {
        level: u8,
        spans: Vec<TextSpan>,
    },
    Paragraph {
        spans: Vec<TextSpan>,
    },
    Code {
        lang: String,
        text: String,
    },
    ListItem {
        indent: u8,
        /// Digits of the enclosing ordered list's last number (0: bullets).
        digits: u8,
        marker: Marker,
        spans: Vec<TextSpan>,
    },
    /// Text inside `depth` nested block quotes.
    Quote {
        depth: u8,
        spans: Vec<TextSpan>,
    },
    /// The header row, then the body rows.
    Table {
        align: Vec<ColumnAlign>,
        rows: Vec<Vec<Vec<TextSpan>>>,
    },
    /// A paragraph that is a single image.
    Image {
        src: String,
        alt: String,
    },
    Rule,
    /// The divider that starts the footnote section.
    Footnotes,
}

/// Where a block sits.
#[derive(Clone, Copy)]
struct Context<'a> {
    quote: u8,
    /// List nesting, 0 outside lists.
    lists: u8,
    /// Digits of the innermost list's last number; 0 for a bullet list.
    digits: u8,
    notes: &'a Footnotes,
}

/// Append the pieces of top-level `blocks`, recording where each starts;
/// footnote references show their number in `notes`.
pub(crate) fn flatten(
    blocks: &[Block],
    notes: &Footnotes,
    pieces: &mut Vec<Piece>,
    starts: &mut Vec<usize>,
) {
    let top = Context {
        quote: 0,
        lists: 0,
        digits: 0,
        notes,
    };
    for block in blocks {
        starts.push(pieces.len());
        push_block(block, top, None, pieces);
    }
}

/// `lead`: an item's marker, put on its first block.
fn push_block(block: &Block, cx: Context, lead: Option<Marker>, out: &mut Vec<Piece>) {
    let show = |spans: &[TextSpan]| cx.notes.show(spans);
    match &block.kind {
        BlockKind::Paragraph(spans) => out.push(text_piece(show(spans), cx, lead)),
        BlockKind::Heading { level, spans } => out.push(Piece::Heading {
            level: *level,
            spans: show(spans),
        }),
        BlockKind::Code { lang, text } => out.push(Piece::Code {
            lang: lang.clone(),
            text: text.clone(),
        }),
        BlockKind::Html(text) => out.push(Piece::Code {
            lang: String::new(),
            text: text.clone(),
        }),
        BlockKind::Rule => out.push(Piece::Rule),
        BlockKind::Table { align, rows } => out.push(Piece::Table {
            align: align.clone(),
            rows: rows
                .iter()
                .map(|row| row.iter().map(|cell| show(cell)).collect())
                .collect(),
        }),
        BlockKind::FootnoteDefinition { .. } => {}
        BlockKind::Quote => {
            let inner = Context {
                quote: cx.quote.saturating_add(1).min(MAX_QUOTE_DEPTH),
                ..cx
            };
            for child in &block.children {
                push_block(child, inner, None, out);
            }
        }
        BlockKind::List { ordered, start, .. } => {
            let last = start.saturating_add(block.children.len().saturating_sub(1) as u32);
            let inner = Context {
                lists: cx.lists.saturating_add(1),
                digits: if *ordered {
                    last.checked_ilog10().unwrap_or(0) as u8 + 1
                } else {
                    0
                },
                ..cx
            };
            for (n, item) in block.children.iter().enumerate() {
                let marker = match (item.kind.clone(), ordered) {
                    (BlockKind::Item { task: Some(done) }, _) => Marker::Task(done),
                    (_, true) => Marker::Number(start.saturating_add(n as u32)),
                    _ => Marker::Bullet,
                };
                let mut lead = Some(marker);
                if item.children.is_empty() {
                    out.push(text_piece(Vec::new(), inner, lead));
                }
                for child in &item.children {
                    push_block(child, inner, lead.take(), out);
                }
            }
        }
        _ => {
            for child in &block.children {
                push_block(child, cx, None, out);
            }
        }
    }
}

fn text_piece(spans: Vec<TextSpan>, cx: Context, lead: Option<Marker>) -> Piece {
    if cx.lists > 0 {
        return Piece::ListItem {
            indent: (cx.lists - 1).min(MAX_LIST_INDENT),
            digits: cx.digits,
            marker: lead.unwrap_or(Marker::None),
            spans,
        };
    }
    if cx.quote > 0 {
        return Piece::Quote {
            depth: cx.quote,
            spans,
        };
    }
    // A paragraph that is one image (blank text around it aside) shows it.
    let mut solid = spans
        .iter()
        .filter(|s| !s.text.trim().is_empty() || s.image.is_some());
    if let (Some(only), None) = (solid.next(), solid.next()) {
        if let Some(src) = &only.image {
            return Piece::Image {
                src: src.clone(),
                alt: only.text.clone(),
            };
        }
    }
    Piece::Paragraph { spans }
}
