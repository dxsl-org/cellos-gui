// SPDX-License-Identifier: MIT OR Apache-2.0
//! The footnote section at the end of the document: a divider, then each
//! numbered note as an ordered list item showing the label's first
//! definition and ending in a back link `↩` to `#fnref-<n>`. Definitions
//! show nowhere else, uncited ones not at all.

extern crate alloc;
use alloc::{collections::BTreeSet, format, string::String, vec, vec::Vec};
use core::ops::Range;

use super::notes::Footnotes;
use super::{push_block, Context, Marker, Piece};
use crate::widgets::markdown::parse::{Block, BlockKind};
use crate::widgets::text::TextSpan;

/// Digits of the widest number of `count` notes.
fn digits(count: usize) -> u8 {
    count.max(1).ilog10() as u8 + 1
}

impl Footnotes {
    /// Pieces of the section, the last of the document's pieces.
    pub fn pieces(&self) -> usize {
        if self.note_pieces.is_empty() {
            0
        } else {
            1 + self.note_pieces.iter().sum::<usize>()
        }
    }

    /// The definition shown at piece `i` of the section: its top-level
    /// block and the child indices that lead to it.
    pub fn note_at(&self, i: usize) -> Option<(usize, &[usize])> {
        let mut i = i.checked_sub(1)?;
        for (note, &count) in self.note_pieces.iter().enumerate() {
            if i < count {
                return self.first_def(&self.order[note]);
            }
            i -= count;
        }
        None
    }

    fn first_def(&self, label: &str) -> Option<(usize, &[usize])> {
        self.marks.iter().enumerate().find_map(|(i, m)| {
            let (_, path) = m.defs.iter().find(|(l, _)| l == label)?;
            Some((i, path.as_slice()))
        })
    }

    /// The section pieces to replace now that the notes were `old` (labels
    /// in number order) and the definitions of `defined` may have changed:
    /// ranges of the old section's pieces and what takes their place.
    pub(super) fn section_changes(
        &mut self,
        blocks: &[Block],
        old: &[String],
        defined: &BTreeSet<String>,
    ) -> Vec<(Range<usize>, Vec<Piece>)> {
        let new_len = self.order.len();
        let mut flattened = 0;
        let mut edits = Vec::new();
        let mut counts = Vec::with_capacity(new_len);
        if old.is_empty() != (new_len == 0) || digits(old.len()) != digits(new_len) {
            // The divider comes or goes, or every marker widens: all again.
            let mut out = Vec::new();
            if new_len > 0 {
                out.push(Piece::Footnotes);
            }
            for note in 0..new_len {
                let at = out.len();
                self.note(blocks, note, &mut out);
                counts.push(out.len() - at);
            }
            flattened = new_len;
            edits.push((0..self.pieces(), out));
        } else {
            let changed = |i: usize| {
                i >= old.len()
                    || i >= new_len
                    || old[i] != self.order[i]
                    || defined.contains(&self.order[i])
            };
            let (mut i, mut offset) = (0, 1);
            while i < old.len().max(new_len) {
                if !changed(i) {
                    counts.push(self.note_pieces[i]);
                    offset += self.note_pieces[i];
                    i += 1;
                    continue;
                }
                let (from, mut out) = (offset, Vec::new());
                while i < old.len().max(new_len) && changed(i) {
                    if i < old.len() {
                        offset += self.note_pieces[i];
                    }
                    if i < new_len {
                        let at = out.len();
                        self.note(blocks, i, &mut out);
                        counts.push(out.len() - at);
                        flattened += 1;
                    }
                    i += 1;
                }
                edits.push((from..offset, out));
            }
        }
        self.note_pieces = counts;
        self.notes_flattened += flattened;
        edits
    }

    /// Append note `i`: its definition's blocks, the first led by its
    /// number (on an item of its own if that block is not a paragraph),
    /// the last ending in the back link.
    fn note(&self, blocks: &[Block], i: usize, out: &mut Vec<Piece>) {
        let (n, digits) = (i + 1, digits(self.order.len()));
        let Some((top, path)) = self.first_def(&self.order[i]) else {
            return;
        };
        let def = path.iter().fold(&blocks[top], |b, &c| &b.children[c]);
        let cx = Context {
            quote: 0,
            lists: 1,
            digits,
            notes: self,
        };
        let (first, marker) = (out.len(), Marker::Number(n as u32));
        let mut lead = Some(marker);
        if !matches!(
            def.children.first().map(|b| &b.kind),
            Some(BlockKind::Paragraph(_))
        ) {
            out.push(item(digits, lead.take(), Vec::new()));
        }
        for child in &def.children {
            push_block(child, cx, lead.take(), out);
        }
        let back = TextSpan::link("↩", format!("#fnref-{n}"));
        match out[first..].last_mut() {
            Some(Piece::ListItem { spans, .. }) => {
                if !spans.is_empty() {
                    spans.push(TextSpan::plain(" "));
                }
                spans.push(back);
            }
            _ => out.push(item(digits, None, vec![back])),
        }
    }
}

fn item(digits: u8, marker: Option<Marker>, spans: Vec<TextSpan>) -> Piece {
    Piece::ListItem {
        indent: 0,
        digits,
        marker: marker.unwrap_or(Marker::None),
        spans,
    }
}
