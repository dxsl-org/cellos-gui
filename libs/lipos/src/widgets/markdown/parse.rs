// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown (CommonMark + GitHub extensions) → a tree of [`Block`]s.
//!
//! # Supported syntax
//! Blocks: paragraphs (continuation and lazy lines), ATX and setext headings,
//! block quotes, bullet and ordered lists (nesting, continuation, tight or
//! loose), task items `- [ ]`/`- [x]`, fenced (```` ``` ````, `~~~`) and
//! indented code, tables with alignment, thematic breaks, HTML blocks (kept as
//! text). Inlines: emphasis and strong emphasis by the CommonMark delimiter
//! rules (flanking, the rule of three, `openers_bottom`), `~strike~` and
//! `~~strike~~`, code spans, inline links and images, `<scheme:…>` and
//! `<email>` autolinks, bare `www.`/`http(s)://` links, hard breaks,
//! backslash escapes, numeric and common named entities.
//!
//! Not supported: link reference definitions and reference links (they would
//! let later text change earlier blocks, which [`IncrementalDoc`] relies on
//! not happening), footnotes, inline HTML as markup (it stays text), and the
//! less common named entities. Unlike CommonMark, a code block left open (no
//! closing fence) and an HTML block drop their trailing blank lines, so a
//! block's source range always reproduces it.
//!
//! # Untrusted input
//! Markdown from an LLM or a remote peer is untrusted. Parsing is a single
//! pass over the lines plus a linear inline pass per leaf: containers nest at
//! most [`MAX_NESTING`] deep (deeper markers stay text), a table has at most
//! [`MAX_TABLE_COLUMNS`] columns (a wider one stays a paragraph), and link
//! destinations nest parentheses at most 32 deep. Link and image URLs are
//! reported as written, `javascript:` included: the app decides what to open
//! or fetch.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use crate::widgets::text::TextSpan;

mod block;
mod build;
mod emphasis;
mod html;
mod incremental;
mod inline;
mod line;
mod link;
mod starts;
mod table;
mod tree;

pub use incremental::IncrementalDoc;
pub(crate) use inline::parse_inlines;

/// Deepest nesting of block quotes, lists and list items.
pub const MAX_NESTING: usize = 32;

/// Most columns a table may have.
pub const MAX_TABLE_COLUMNS: usize = 64;

/// A block and the source bytes it was parsed from.
///
/// `source` runs from the start of the block's first line (after the markers
/// of the blocks containing it) to the end of its last line, line ending and
/// trailing blank lines excluded. Slicing a top-level block's range out of
/// the document and parsing it alone gives the same block.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// What the block is.
    pub kind: BlockKind,
    /// Byte range in the parsed source.
    pub source: Range<usize>,
    /// Nested blocks: the items of a list, the blocks of an item or a quote.
    pub children: Vec<Block>,
}

/// The kind of a [`Block`], with its leaf content.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum BlockKind {
    /// Inline text; soft line breaks are spaces, hard breaks `\n`.
    Paragraph(Vec<TextSpan>),
    /// A heading of level 1–6.
    Heading {
        /// 1 to 6.
        level: u8,
        /// The heading's text.
        spans: Vec<TextSpan>,
    },
    /// A list; its children are [`BlockKind::Item`]s.
    List {
        /// Numbered (`1.`, `1)`) rather than bulleted.
        ordered: bool,
        /// Number of the first item (0 for bullets).
        start: u32,
        /// No blank line between items or their blocks: render items
        /// without paragraph spacing.
        tight: bool,
    },
    /// A list item; its children are its blocks.
    Item {
        /// `Some(checked)` for a task item (`- [ ]`, `- [x]`).
        task: Option<bool>,
    },
    /// A block quote; its children are its blocks.
    Quote,
    /// Fenced or indented code.
    Code {
        /// First word of the fence's info string; empty if none.
        lang: String,
        /// The code, each line ending in `\n`.
        text: String,
    },
    /// A table.
    Table {
        /// Alignment of each column.
        align: Vec<ColumnAlign>,
        /// The header row, then the body rows; every row has one cell per
        /// column.
        rows: Vec<Vec<Vec<TextSpan>>>,
    },
    /// A thematic break.
    Rule,
    /// An HTML block, as written (each line ending in `\n`).
    Html(String),
}

/// How a table column aligns its cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnAlign {
    /// No alignment given (`---`).
    None,
    /// `:--`
    Left,
    /// `:-:`
    Center,
    /// `--:`
    Right,
}

/// Parse a whole document.
pub fn parse(source: &str) -> Vec<Block> {
    block::Parser::run(source, 0, &[]).into_blocks()
}
