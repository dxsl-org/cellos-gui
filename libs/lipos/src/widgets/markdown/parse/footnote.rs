// SPDX-License-Identifier: MIT OR Apache-2.0
//! GFM footnotes in the parser: `[^label]:` definition starts, `[^label]`
//! reference labels, and the defined labels references resolve against.
//!
//! A `[^label]` is a reference only if the document defines the label,
//! before or after it, so a block's spans depend on text outside it. The
//! parser therefore collects every definition's label before it builds the
//! blocks' inlines ([`Labels`]), and records which labels each top-level
//! block mentions, so [`IncrementalDoc`](super::IncrementalDoc) rebuilds just
//! those blocks when a label starts or stops counting.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use super::block::{Kind, Parser};
use super::line::Line;
use super::{Block, MAX_NESTING};

mod labels;

pub(crate) use labels::Labels;

/// Most bytes in a label (CommonMark's link label limit); a longer one is
/// text, so a label costs at most this much to scan and compare.
const MAX_LABEL: usize = 999;

/// What inline references resolve against while blocks are built.
pub(super) struct Refs<'a> {
    labels: &'a Labels,
    /// Normalized labels of the `[^label]`s seen, defined or not; repeats
    /// included until [`take_mentions`](Self::take_mentions).
    mentions: Vec<String>,
}

impl<'a> Refs<'a> {
    pub fn new(labels: &'a Labels) -> Self {
        Self {
            labels,
            mentions: Vec::new(),
        }
    }

    /// `[^label]` at the start of `text`, exactly: the normalized label if
    /// it is defined. Records the mention either way.
    pub fn resolve(&mut self, text: &str) -> Option<String> {
        let (raw, _) = label(text).filter(|&(_, len)| len == text.len())?;
        let label = normalize(raw);
        let defined = self.labels.contains(&label);
        self.mentions.push(label.clone());
        defined.then_some(label)
    }

    /// The labels mentioned so far, sorted, each once; starts over.
    pub fn take_mentions(&mut self) -> Vec<String> {
        let mut mentions = core::mem::take(&mut self.mentions);
        mentions.sort_unstable();
        mentions.dedup();
        mentions
    }
}

/// `[^label]` at the start of `text`: the label as written and the bytes up
/// to the `]`. A label is not blank, holds no unescaped bracket and is at
/// most [`MAX_LABEL`] bytes.
pub(super) fn label(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix("[^")?;
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len().min(MAX_LABEL + 1) {
        match bytes[i] {
            b']' => {
                let label = &rest[..i];
                return (!label.trim().is_empty()).then_some((label, i + 3));
            }
            b'[' => return None,
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
            _ => i += 1,
        }
    }
    None
}

impl Parser {
    /// A definition starting at `ln`'s cursor, `depth` containers deep
    /// (it may interrupt a paragraph): opens it after closing the blocks
    /// `unmatched` leaves open, moves the cursor to its first line's text
    /// (which starts its first block) and returns it.
    pub(super) fn open_footnote(
        &mut self,
        ln: &mut Line,
        start: usize,
        depth: usize,
        (closed, matched): (&mut bool, usize),
        complete: bool,
    ) -> Option<usize> {
        let (label, len) = definition(ln.rest()).filter(|_| depth < MAX_NESTING)?;
        let label = normalize(label);
        self.close_unmatched(closed, matched, ln, complete);
        ln.advance_to_nonspace();
        ln.advance(len, false);
        ln.advance_to_nonspace();
        Some(self.add(Kind::Footnote { label }, start, ln, complete))
    }
}

/// A definition start `[^label]:` at the start of `line`: its label (as
/// written) and the bytes up to the `:` included.
pub(super) fn definition(line: &str) -> Option<(&str, usize)> {
    let (label, len) = label(line)?;
    (line.as_bytes().get(len) == Some(&b':')).then_some((label, len + 1))
}

/// A label as it matches: case folded, white space runs as one space.
pub(crate) fn normalize(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for word in label.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

/// The labels of the definitions in `block` and the blocks inside it, in
/// order.
pub(super) fn defined_in(block: &Block, out: &mut Vec<String>) {
    if let super::BlockKind::FootnoteDefinition { label } = &block.kind {
        out.push(label.clone());
    }
    for child in &block.children {
        defined_in(child, out);
    }
}

/// The top-level block at `range` of `source`, built alone with references
/// resolved against `labels` (a top-level block's range parses alone to the
/// same block).
pub(super) fn rebuild(source: &str, range: Range<usize>, labels: &Labels) -> Vec<Block> {
    Parser::run(&source[..range.end], range.start, &[])
        .into_blocks(labels)
        .0
}

/// Build again the blocks outside `skip` that mention a label of `flipped`
/// (it started or stopped counting), from their source ranges in
/// `source`; returns the indices of those that changed, ascending.
pub(super) fn refresh(
    source: &str,
    blocks: &mut [Block],
    mentions: &[Vec<String>],
    skip: Range<usize>,
    labels: &Labels,
    mut flipped: Vec<String>,
) -> Vec<usize> {
    flipped.sort_unstable();
    let mut changed = Vec::new();
    for (i, (block, mentioned)) in blocks.iter_mut().zip(mentions).enumerate() {
        let hit = |m: &String| flipped.binary_search(m).is_ok();
        if skip.contains(&i) || !mentioned.iter().any(hit) {
            continue;
        }
        let mut rebuilt = rebuild(source, block.source.clone(), labels);
        debug_assert_eq!(rebuilt.len(), 1, "a top-level block parses alone");
        if rebuilt.len() == 1 && rebuilt[0] != *block {
            *block = rebuilt.swap_remove(0);
            changed.push(i);
        }
    }
    changed
}
