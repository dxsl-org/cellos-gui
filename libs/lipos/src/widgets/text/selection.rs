// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text selection shared by editable and read-only text: word boundaries
//! (UAX #29), grapheme steps, and the [`SelectableText`] view a
//! [`SelectableArea`](crate::widgets::SelectableArea) selects across.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::layout::{Point, Rect};

/// The word at byte `pos` of `text` by UAX #29 (a run of spaces or a
/// punctuation mark is its own "word"): what a double click selects. At the
/// end of the text, the last word. Ideographs are one word each (UAX #29 has
/// no dictionary).
pub(crate) fn word_at(text: &str, pos: usize) -> Range<usize> {
    let pos = pos.min(text.len());
    let mut last = 0..0;
    for (start, word) in text.split_word_bound_indices() {
        let range = start..start + word.len();
        if range.contains(&pos) {
            return range;
        }
        last = range;
    }
    last
}

/// The grapheme boundary after (`forward`) or before byte `pos` of `text`.
pub(crate) fn step(text: &str, pos: usize, forward: bool) -> usize {
    let mut at = 0;
    for (start, g) in text.grapheme_indices(true) {
        if forward && start >= pos {
            return start + g.len();
        }
        if !forward && start + g.len() >= pos {
            return start;
        }
        at = start + g.len();
    }
    if forward {
        text.len()
    } else {
        at.min(pos)
    }
}

/// Read-only text a selection can cover. Positions are byte offsets into
/// the widget's plain text ([`text_in`](Self::text_in) of `0..text_len()`);
/// points and boxes are window coordinates.
pub trait SelectableText {
    /// Bytes of plain text.
    fn text_len(&self) -> usize;

    /// The box the text is laid out in: a point above it selects from its
    /// start, below it to its end.
    fn text_bounds(&self) -> Rect;

    /// The position nearest `p`.
    fn hit(&self, p: Point) -> usize;

    /// Boxes covering `range`, appended to `out`.
    fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>);

    /// The plain text of `range`; blocks are separated by `\n`.
    fn text_in(&self, range: Range<usize>) -> String;

    /// The source `range` was rendered from (Markdown's source of the blocks
    /// it touches), `None` if the widget has no other form.
    fn source_in(&self, _range: Range<usize>) -> Option<String> {
        None
    }

    /// The word at `pos` (a double click).
    fn word_at(&self, pos: usize) -> Range<usize> {
        word_at(&self.text_in(0..self.text_len()), pos)
    }

    /// The block at `pos` (a triple click): by default the line between
    /// `\n`s.
    fn block_at(&self, pos: usize) -> Range<usize> {
        let text = self.text_in(0..self.text_len());
        let pos = pos.min(text.len());
        let start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
        start..end
    }

    /// The grapheme boundary after (`forward`) or before `pos`.
    fn step(&self, pos: usize, forward: bool) -> usize {
        step(&self.text_in(0..self.text_len()), pos, forward)
    }
}
