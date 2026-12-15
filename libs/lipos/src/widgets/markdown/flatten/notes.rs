// SPDX-License-Identifier: MIT OR Apache-2.0
//! Footnotes as GitHub shows them: references are numbered in the order of
//! their first appearance (reading definitions where they are written) and
//! link to `#fn-<n>`; the first definition of each referenced label is
//! listed in that order at the end (`section.rs`). The links go to the
//! app's link handler like any other.
//!
//! Kept up to date per edit: numbers before the first edited block cannot
//! change (they follow the first references, and those blocks' references
//! are as they were), so an update renumbers from there on, and shows again
//! only the blocks citing a label whose number changed and the notes whose
//! label, number or definition changed.

extern crate alloc;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::ops::Range;

use super::Piece;
use crate::widgets::markdown::parse::{Block, BlockKind};
use crate::widgets::text::TextSpan;

/// The label a parsed footnote reference links to.
pub(super) fn reference(span: &TextSpan) -> Option<&str> {
    let link = span.link.as_deref().filter(|_| span.superscript)?;
    link.strip_prefix("#fn-")
}

/// Top-level blocks `old` (of the previous blocks) became `new`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BlockEdit {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// The footnote references and definitions of one top-level block.
#[derive(Default)]
pub(super) struct Marks {
    /// Labels referenced, in reading order, each once.
    refs: Vec<String>,
    /// Labels defined, with the child indices that lead to the definition.
    pub defs: Vec<(String, Vec<usize>)>,
    /// How many labels are numbered at this block (first referenced here).
    firsts: usize,
}

impl Marks {
    fn of(block: &Block) -> Self {
        let mut marks = Self::default();
        marks.walk(block, &mut Vec::new(), &mut BTreeSet::new());
        marks
    }

    /// Recursion is bounded by the parser's `MAX_NESTING`.
    fn walk(&mut self, block: &Block, path: &mut Vec<usize>, seen: &mut BTreeSet<String>) {
        let mut spans = |spans: &[TextSpan]| {
            for label in spans.iter().filter_map(reference) {
                if seen.insert(String::from(label)) {
                    self.refs.push(String::from(label));
                }
            }
        };
        match &block.kind {
            BlockKind::Paragraph(s) | BlockKind::Heading { spans: s, .. } => spans(s),
            BlockKind::Table { rows, .. } => rows.iter().flatten().for_each(|s| spans(s)),
            BlockKind::FootnoteDefinition { label } => {
                self.defs.push((label.clone(), path.clone()));
            }
            _ => {}
        }
        for (i, child) in block.children.iter().enumerate() {
            path.push(i);
            self.walk(child, path, seen);
            path.pop();
        }
    }

    fn is_empty(&self) -> bool {
        self.refs.is_empty() && self.defs.is_empty()
    }
}

/// What an update shows again besides the edited blocks.
#[derive(Default)]
pub(crate) struct Changes {
    /// Other blocks citing a renumbered label (indices into the new blocks).
    pub blocks: Vec<usize>,
    /// Section pieces replaced: a range of the old section's pieces and the
    /// pieces in its place.
    pub section: Vec<(Range<usize>, Vec<Piece>)>,
}

/// The footnotes of the widget's document, kept along its pieces.
#[derive(Default)]
pub(crate) struct Footnotes {
    /// Per top-level block.
    pub(super) marks: Vec<Marks>,
    /// The labels numbered, in order: number `i + 1` is `order[i]`.
    pub(super) order: Vec<String>,
    numbers: BTreeMap<String, usize>,
    /// Pieces of each note, after the section's divider.
    pub(super) note_pieces: Vec<usize>,
    /// Notes flattened so far (tests count them).
    pub notes_flattened: usize,
}

impl Footnotes {
    /// Bring the numbers and the section up to date with `blocks` after
    /// `edits` (ascending, disjoint): returns what else to show again.
    pub fn update(&mut self, blocks: &[Block], edits: &[BlockEdit]) -> Changes {
        let Some(first) = edits.first() else {
            return Changes::default();
        };
        // Labels numbered at or after the first edit may renumber.
        let later: usize = self.marks[first.old.start..].iter().map(|m| m.firsts).sum();
        let mut touched = false;
        let mut defined = BTreeSet::new();
        // One pass over the marks from the first edit on.
        let mut rest = self.marks.split_off(first.old.start).into_iter();
        let mut next = first.old.start;
        for edit in edits {
            self.marks.extend(rest.by_ref().take(edit.old.start - next));
            let old: Vec<Marks> = rest.by_ref().take(edit.old.len()).collect();
            let new: Vec<Marks> = blocks[edit.new.clone()].iter().map(Marks::of).collect();
            for m in old.iter().chain(&new) {
                touched |= !m.is_empty();
                defined.extend(m.defs.iter().map(|(label, _)| label.clone()));
            }
            self.marks.extend(new);
            next = edit.old.end;
        }
        self.marks.extend(rest);
        if !touched {
            return Changes::default();
        }
        let from = first.new.start;
        let keep = self.order.len() - later;
        let old_tail: Vec<String> = self.order.drain(keep..).collect();
        for label in &old_tail {
            self.numbers.remove(label);
        }
        for marks in &mut self.marks[from..] {
            marks.firsts = 0;
            for label in &marks.refs {
                if !self.numbers.contains_key(label) {
                    self.order.push(label.clone());
                    self.numbers.insert(label.clone(), self.order.len());
                    marks.firsts += 1;
                }
            }
        }
        // Labels whose number changed, and the blocks citing them.
        let old_numbers: BTreeMap<&String, usize> = old_tail
            .iter()
            .enumerate()
            .map(|(i, l)| (l, keep + i + 1))
            .collect();
        let renumbered: BTreeSet<&String> = old_tail
            .iter()
            .chain(&self.order[keep..])
            .filter(|l| old_numbers.get(l).copied() != self.numbers.get(*l).copied())
            .collect();
        let mut changes = Changes::default();
        if !renumbered.is_empty() {
            // Both ascending: one cursor over the edits.
            let mut at = 0;
            for (i, marks) in self.marks.iter().enumerate().skip(from) {
                while edits.get(at).is_some_and(|e| e.new.end <= i) {
                    at += 1;
                }
                let edited = edits.get(at).is_some_and(|e| e.new.contains(&i));
                if !edited && marks.refs.iter().any(|r| renumbered.contains(r)) {
                    changes.blocks.push(i);
                    defined.extend(marks.defs.iter().map(|(label, _)| label.clone()));
                }
            }
        }
        let old_order: Vec<String> = self.order[..keep]
            .iter()
            .chain(&old_tail)
            .cloned()
            .collect();
        changes.section = self.section_changes(blocks, &old_order, &defined);
        changes
    }

    /// `spans`, each footnote reference showing its number, set apart from
    /// a word before it by a no-break space (copied text and screen readers
    /// keep them apart; the line does not break there).
    pub(super) fn show(&self, spans: &[TextSpan]) -> Vec<TextSpan> {
        let mut out: Vec<TextSpan> = Vec::with_capacity(spans.len());
        for span in spans {
            let Some(n) = reference(span).and_then(|label| self.numbers.get(label)) else {
                out.push(span.clone());
                continue;
            };
            let glued = out
                .last()
                .and_then(|s| s.text.chars().next_back())
                .is_some_and(|c| !c.is_whitespace());
            if glued {
                out.push(TextSpan::plain("\u{a0}").superscript());
            }
            let mut number = span.clone();
            number.text = n.to_string();
            number.link = Some(format!("#fn-{n}"));
            out.push(number);
        }
        out
    }
}
