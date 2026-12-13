// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parsed nodes → `Block`s: inline parsing of leaves, list tightness, code
//! text. Recursion is bounded by `MAX_NESTING`.

extern crate alloc;
use alloc::{string::String, vec::Vec};

use super::block::{Kind, Node};
use super::link::unescape;
use super::table::row_cells;
use super::{parse_inlines, Block, BlockKind};

pub(super) fn build(mut nodes: Vec<Node>) -> Vec<Block> {
    let top = core::mem::take(&mut nodes[0].children);
    top.into_iter()
        .map(|id| build_node(&mut nodes, id))
        .collect()
}

fn build_node(nodes: &mut [Node], id: usize) -> Block {
    let children = core::mem::take(&mut nodes[id].children);
    let text = core::mem::take(&mut nodes[id].text);
    let kind = core::mem::replace(&mut nodes[id].kind, Kind::Document);
    let source = nodes[id].start..nodes[id].end;
    let kind = match kind {
        Kind::Document => unreachable!("the document is never a child"),
        Kind::Quote => BlockKind::Quote,
        Kind::List { ordered, start, .. } => BlockKind::List {
            ordered,
            start,
            tight: tight(nodes, &children),
        },
        Kind::Item { task, .. } => BlockKind::Item { task },
        Kind::Paragraph { .. } => BlockKind::Paragraph(parse_inlines(trim_end(&text))),
        Kind::Heading { level } => BlockKind::Heading {
            level,
            spans: parse_inlines(trim_end(text.trim_start_matches([' ', '\t']))),
        },
        Kind::Fenced { info, closed, .. } => {
            let info = unescape(&info);
            let lang = info.split([' ', '\t']).next().unwrap_or("");
            BlockKind::Code {
                lang: String::from(lang),
                text: if closed {
                    text
                } else {
                    strip_trailing_blank_lines(text)
                },
            }
        }
        Kind::Indented => BlockKind::Code {
            lang: String::new(),
            text: strip_trailing_blank_lines(text),
        },
        Kind::Html { .. } => BlockKind::Html(strip_trailing_blank_lines(text)),
        Kind::Table { align, rows } => BlockKind::Table {
            rows: rows.iter().map(|r| row_cells(r, align.len())).collect(),
            align,
        },
        Kind::Rule => BlockKind::Rule,
    };
    let children = children.into_iter().map(|c| build_node(nodes, c)).collect();
    Block {
        kind,
        source,
        children,
    }
}

fn trim_end(s: &str) -> &str {
    s.trim_end_matches([' ', '\t', '\n'])
}

/// A list is loose when a blank line separates two of its items, or two
/// blocks directly inside one item.
fn tight(nodes: &[Node], items: &[usize]) -> bool {
    let gap = |siblings: &[usize]| {
        siblings
            .windows(2)
            .any(|w| nodes[w[1]].start_line > nodes[w[0]].end_line + 1)
    };
    !gap(items) && !items.iter().any(|&item| gap(&nodes[item].children))
}

fn strip_trailing_blank_lines(mut text: String) -> String {
    let body = text.trim_end_matches([' ', '\t', '\n']).len();
    match text[body..].find('\n') {
        Some(nl) if body > 0 => text.truncate(body + nl + 1),
        _ => text.truncate(body),
    }
    text
}
