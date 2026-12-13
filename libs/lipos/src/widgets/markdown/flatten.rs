// SPDX-License-Identifier: MIT OR Apache-2.0
//! The block tree flattened into the pieces the widget lays out one by one.
//!
//! The widget draws headings, paragraphs, list items, quotes, code and
//! rules. Other blocks degrade to readable text: an ordered item's number and
//! a task's box lead its text (`1. [x] done`), table rows become text rows
//! with ` | ` between cells, HTML shows as code, and blocks nested in a quote
//! or item keep their own look.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};

use super::parse::{Block, BlockKind};
use crate::widgets::text::TextSpan;

/// Deepest list indent drawn; deeper items draw at this level.
pub(crate) const MAX_LIST_INDENT: u8 = 16;

/// One laid-out unit of the document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        spans: Vec<TextSpan>,
    },
    Code {
        lines: Vec<String>,
    },
    /// `bullet`: drawn left of the text; `None` on an item's later blocks.
    ListItem {
        indent: u8,
        bullet: Option<char>,
        spans: Vec<TextSpan>,
    },
    Quote {
        spans: Vec<TextSpan>,
    },
    Rule,
}

/// Where a block sits.
#[derive(Clone, Copy)]
struct Context {
    quote: bool,
    /// List nesting, 0 outside lists.
    lists: u8,
}

/// Append the pieces of top-level `blocks`, recording where each starts.
pub(crate) fn flatten(blocks: &[Block], pieces: &mut Vec<Piece>, starts: &mut Vec<usize>) {
    let top = Context {
        quote: false,
        lists: 0,
    };
    for block in blocks {
        starts.push(pieces.len());
        push_block(block, top, None, pieces);
    }
}

/// `lead`: an item's marker, put on its first paragraph.
fn push_block(block: &Block, cx: Context, lead: Option<Lead>, out: &mut Vec<Piece>) {
    match &block.kind {
        BlockKind::Paragraph(spans) => out.push(text_piece(spans.clone(), cx, lead)),
        BlockKind::Heading { level, spans } => out.push(Piece::Heading {
            level: *level,
            text: spans.iter().map(|s| s.text.as_str()).collect(),
        }),
        BlockKind::Code { text, .. } | BlockKind::Html(text) => out.push(Piece::Code {
            lines: text.lines().map(String::from).collect(),
        }),
        BlockKind::Rule => out.push(Piece::Rule),
        BlockKind::Table { rows, .. } => {
            for row in rows {
                let mut spans = Vec::new();
                for (i, cell) in row.iter().enumerate() {
                    if i > 0 {
                        spans.push(TextSpan::plain(" | "));
                    }
                    spans.extend(cell.iter().cloned());
                }
                out.push(text_piece(spans, cx, None));
            }
        }
        BlockKind::Quote => {
            let inner = Context { quote: true, ..cx };
            for child in &block.children {
                push_block(child, inner, None, out);
            }
        }
        BlockKind::List { ordered, start, .. } => {
            let inner = Context {
                lists: cx.lists.saturating_add(1),
                ..cx
            };
            for (n, item) in block.children.iter().enumerate() {
                let task = match item.kind {
                    BlockKind::Item { task } => task,
                    _ => None,
                };
                let number = ordered.then(|| start.saturating_add(n as u32));
                let mut lead = Some(Lead { number, task });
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

/// A list item's marker.
#[derive(Clone, Copy)]
struct Lead {
    number: Option<u32>,
    task: Option<bool>,
}

fn text_piece(mut spans: Vec<TextSpan>, cx: Context, lead: Option<Lead>) -> Piece {
    if cx.lists == 0 {
        return if cx.quote {
            Piece::Quote { spans }
        } else {
            Piece::Paragraph { spans }
        };
    }
    let indent = (cx.lists - 1).min(MAX_LIST_INDENT);
    let mut bullet = None;
    if let Some(lead) = lead {
        let mut prefix = String::new();
        match lead.number {
            Some(n) => prefix.push_str(&format!("{n}. ")),
            None => bullet = Some('*'),
        }
        if let Some(checked) = lead.task {
            prefix.push_str(if checked { "[x] " } else { "[ ] " });
        }
        if !prefix.is_empty() {
            spans.insert(0, TextSpan::plain(prefix));
        }
    }
    Piece::ListItem {
        indent,
        bullet,
        spans,
    }
}
