// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bringing the pieces and their layout up to date after a parse: only the
//! blocks the parse changed or rebuilt, those showing other footnote
//! numbers, and the footnote notes that changed are flattened and laid out
//! again; everything else keeps its pieces and layout.

extern crate alloc;
use alloc::{string::String, vec, vec::Vec};
use core::cell::RefCell;
use core::ops::Range;

use super::Doc;
use crate::signal::Signal;
use crate::text::Fonts;
use crate::widgets::markdown::flatten::{flatten, BlockEdit, Piece};
use crate::widgets::markdown::parse::IncrementalDoc;
use crate::widgets::markdown::relayout::{relayout, Replaced};

/// Old pieces `old` give way to `new`; `starts` holds where each of the new
/// top-level blocks starts in `new` (none for the footnote section).
struct PieceEdit {
    old: Range<usize>,
    new: Vec<Piece>,
    starts: Vec<usize>,
}

impl Doc {
    /// Bring the layout up to date with `source` (first copying `text` into
    /// it if that changed) at `(width, px)`.
    pub(crate) fn update(
        &mut self,
        source: &RefCell<IncrementalDoc>,
        text: Option<&Signal<String>>,
        width: f32,
        px: f32,
        fonts: &Fonts,
    ) {
        let mut source = source.borrow_mut();
        if core::mem::take(&mut self.stale) {
            if let Some(text) = text {
                source.set(&text.get());
            }
        }
        source.update();
        let generation = source.generation();
        let same_key = self.width == width && self.px == px;
        let images = self.hooks.loaded.take() && self.mark_loaded_images();
        self.changed_from = None;
        if generation == self.seen && same_key && !images {
            return;
        }
        let mut edits = block_edits(&source, self.seen, self.starts.len());
        let blocks = source.blocks();
        let body_end = self.pieces.len() - self.footnotes.pieces();
        let changes = self.footnotes.update(blocks, &edits);
        add_blocks(&mut edits, &changes.blocks);
        let piece = |i: usize| self.starts.get(i).copied().unwrap_or(body_end);
        let mut piece_edits: Vec<PieceEdit> = edits
            .iter()
            .map(|e| {
                let (mut new, mut starts) = (Vec::new(), Vec::new());
                flatten(
                    &blocks[e.new.clone()],
                    &self.footnotes,
                    &mut new,
                    &mut starts,
                );
                let old = piece(e.old.start)..piece(e.old.end);
                PieceEdit { old, new, starts }
            })
            .collect();
        piece_edits.extend(changes.section.into_iter().map(|(r, new)| PieceEdit {
            old: body_end + r.start..body_end + r.end,
            new,
            starts: Vec::new(),
        }));
        self.splice_starts(&edits, &piece_edits);
        let replaced = self.splice_pieces(piece_edits);
        let laid = core::mem::take(&mut self.laid);
        let mut wraps = self.wraps;
        let (laid, size, first) = relayout(
            &replaced,
            laid,
            &self.pieces,
            same_key,
            width,
            px,
            fonts,
            &mut self.hooks,
            &mut wraps,
        );
        let mut gone = false;
        for r in &replaced {
            gone |= self.hooks.forget(&r.old, &self.pieces[r.at..r.at + r.len]);
        }
        if gone {
            let pieces = &self.pieces;
            let live = |src: &str| {
                pieces
                    .iter()
                    .any(|p| matches!(p, Piece::Image { src: s, .. } if s == src))
            };
            self.hooks.images.retain(|src, _| live(src));
        }
        // From the previous block's bottom: the gap above a block changes too.
        self.changed_from = first.map(|i| match i.checked_sub(1).and_then(|p| laid.get(p)) {
            Some(above) => above.y + above.size.h,
            None => 0.0,
        });
        (self.laid, self.size, self.seen, self.wraps) = (laid, size, generation, wraps);
        (self.width, self.px) = (width, px);
    }

    /// Where each top-level block starts after `edits` (ascending) became
    /// `pieces` (the first `edits.len()` of them, in the same order).
    fn splice_starts(&mut self, edits: &[BlockEdit], pieces: &[PieceEdit]) {
        let Some(base) = edits.first().map(|e| e.old.start) else {
            return;
        };
        let old: Vec<usize> = self.starts.drain(base..).collect();
        let moved = |o: usize, shift: isize| (old[o - base] as isize + shift) as usize;
        let (mut shift, mut next) = (0isize, base);
        for (e, p) in edits.iter().zip(pieces) {
            self.starts
                .extend((next..e.old.start).map(|o| moved(o, shift)));
            let at = (p.old.start as isize + shift) as usize;
            self.starts.extend(p.starts.iter().map(|s| at + s));
            shift += p.new.len() as isize - p.old.len() as isize;
            next = e.old.end;
        }
        self.starts
            .extend((next..base + old.len()).map(|o| moved(o, shift)));
    }

    /// Applies `edits` (ascending, disjoint) to the pieces in one pass over
    /// those from the first edit on; returns where each now is and what it
    /// replaced.
    fn splice_pieces(&mut self, edits: Vec<PieceEdit>) -> Vec<Replaced> {
        let Some(base) = edits.first().map(|e| e.old.start) else {
            return Vec::new();
        };
        let mut rest = self.pieces.split_off(base).into_iter();
        let mut next = base;
        let mut replaced = Vec::with_capacity(edits.len());
        for e in edits {
            self.pieces.extend(rest.by_ref().take(e.old.start - next));
            let old: Vec<Piece> = rest.by_ref().take(e.old.len()).collect();
            let (at, len) = (self.pieces.len(), e.new.len());
            self.pieces.extend(e.new);
            replaced.push(Replaced { at, len, old });
            next = e.old.end;
        }
        self.pieces.extend(rest);
        replaced
    }
}

/// The block edits of the last parse: its changed blocks and those it
/// rebuilt for their footnotes (every block after a missed parse).
fn block_edits(source: &IncrementalDoc, seen: u64, old_blocks: usize) -> Vec<BlockEdit> {
    if source.generation() == seen {
        return Vec::new();
    }
    if source.generation() != seen + 1 {
        let new = 0..source.blocks().len();
        return vec![BlockEdit {
            old: 0..old_blocks,
            new,
        }];
    }
    let changed = source.changed();
    let mut edits = vec![BlockEdit {
        old: changed.start..changed.start + source.replaced(),
        new: changed,
    }];
    add_blocks(&mut edits, source.refreshed());
    edits
}

/// Adds an edit of one block for each of `blocks` (ascending indices into
/// the new blocks, outside `edits`), keeping `edits` ascending.
fn add_blocks(edits: &mut Vec<BlockEdit>, blocks: &[usize]) {
    let mut added = Vec::with_capacity(blocks.len());
    // Both ascending: blocks the edits before `i` added, carried forward.
    let (mut at, mut grown) = (0, 0isize);
    for &i in blocks {
        while let Some(e) = edits.get(at).filter(|e| e.new.end <= i) {
            grown += e.new.len() as isize - e.old.len() as isize;
            at += 1;
        }
        let old = (i as isize - grown) as usize;
        added.push(BlockEdit {
            old: old..old + 1,
            new: i..i + 1,
        });
    }
    edits.extend(added);
    edits.sort_by_key(|e| e.new.start);
}
