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
//! Footnotes as GitHub writes them: a definition `[^label]:` (at most 3
//! spaces in, and it may interrupt a paragraph) holds the blocks after it,
//! continuation lines indented 4 columns, blank lines included; it stays
//! where it is written, as a [`BlockKind::FootnoteDefinition`]. A reference
//! `[^label]` is one only if some definition, before or after it, has the
//! label (case and white space runs do not count); otherwise it is text.
//! Numbering, the order of the notes and where they show are the renderer's
//! (the [`Markdown`](crate::widgets::Markdown) widget follows GitHub).
//!
//! Not supported: link reference definitions and reference links (they would
//! let later text change earlier blocks, which [`IncrementalDoc`] avoids
//! except for footnote references, rebuilding just the blocks that mention a
//! label when its first definition comes or its last goes), inline HTML as
//! markup (it stays text), and the less common named entities. Unlike
//! CommonMark, a code block left open (no closing fence) and an HTML block
//! drop their trailing blank lines, so a block's source range always
//! reproduces it.
//!
//! # Untrusted input
//! Markdown from an LLM or a remote peer is untrusted. Parsing is a single
//! pass over the lines plus a linear inline pass per leaf: containers nest at
//! most [`MAX_NESTING`] deep (deeper markers stay text), a table has at most
//! [`MAX_TABLE_COLUMNS`] columns (a wider one stays a paragraph), link
//! destinations nest parentheses at most 32 deep, a footnote label is at
//! most 999 bytes, footnote definitions count toward the nesting, and at
//! most [`MAX_FOOTNOTES`] labels count. Link and image URLs are
//! reported as written, `javascript:` included: the app decides what to open
//! or fetch.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use crate::widgets::text::TextSpan;

mod block;
mod build;
mod emphasis;
mod footnote;
mod html;
mod incremental;
mod inline;
mod line;
mod link;
mod starts;
mod table;
mod tree;

pub use incremental::IncrementalDoc;
#[cfg(test)]
pub(crate) use inline::parse_inlines;

/// Deepest nesting of block quotes, lists and list items.
pub const MAX_NESTING: usize = 32;

/// Most columns a table may have.
pub const MAX_TABLE_COLUMNS: usize = 64;

/// Most footnote labels a document defines: past this many distinct
/// labels, only the first this many defined count, and references to the
/// others stay text.
pub const MAX_FOOTNOTES: usize = 1000;

/// A block and the source bytes it was parsed from.
///
/// `source` runs from the start of the block's first line (after the markers
/// of the blocks containing it) to the end of its last line, line ending and
/// trailing blank lines excluded. Slicing a top-level block's range out of
/// the document and parsing it alone gives the same block, but for footnote
/// references whose definition is outside it (alone, they are text).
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
///
/// A footnote reference in a block's spans is a [`TextSpan`] with
/// `superscript` set, the label as written as its text, and `#fn-` and the
/// normalized label (lower case, white space runs as one space) as its link.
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
    /// A footnote definition; its children are its blocks. A renderer shows
    /// the first definition of each referenced label, in the order of their
    /// first references, and none that is never referenced.
    FootnoteDefinition {
        /// The label, normalized: lower case, white space runs as one space.
        label: String,
    },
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
    let parser = block::Parser::run(source, 0, &[]);
    let labels = labels_of(&parser);
    parser.into_blocks(&labels).0
}

/// The footnote labels a whole-document parse defines.
fn labels_of(parser: &block::Parser) -> footnote::Labels {
    let mut labels = footnote::Labels::default();
    let order = || parser.defined().map(String::from).collect();
    labels.recount(parser.defined(), core::iter::empty(), order);
    labels
}

/// The top-level block at `range` of `source` parsed alone, references
/// resolved against the whole document's definitions.
#[cfg(test)]
pub(crate) fn parse_alone(source: &str, range: Range<usize>) -> Vec<Block> {
    let labels = labels_of(&block::Parser::run(source, 0, &[]));
    footnote::rebuild(source, range, &labels)
}
