// SPDX-License-Identifier: MIT OR Apache-2.0
//! Laying a document out again after edits, reusing the layout of every
//! piece outside them (and of the pieces at an edit's ends that it did not
//! change): a block is laid out relative to its own top-left, so it only
//! moves when blocks before it change height.

extern crate alloc;
use alloc::vec::Vec;

use super::block_layout::{lay_block, margins, Hooks, LaidBlock};
use super::flatten::Piece;
use crate::layout::Size;
use crate::text::Fonts;

/// New pieces `at..at + len` took the place of `old`.
pub(crate) struct Replaced {
    pub at: usize,
    pub len: usize,
    pub old: Vec<Piece>,
}

impl Replaced {
    /// Pieces at the start and the end of the edit that did not change.
    fn same_ends(&self, new: &[Piece]) -> (usize, usize) {
        let new = &new[self.at..self.at + self.len];
        let head = self.old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let room = self.old.len().min(new.len()) - head;
        let tail = self.old[head..]
            .iter()
            .rev()
            .zip(new[head..].iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        (head, tail)
    }
}

/// Lay out `new`, the old document after `edits` (ascending, disjoint),
/// reusing `old_laid` for the pieces outside them. `reuse` is false when
/// the width or font changed. Returns the pieces' layout, the document size
/// and the first piece laid out again; `wraps` counts pieces laid out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn relayout(
    edits: &[Replaced],
    old_laid: Vec<LaidBlock>,
    new: &[Piece],
    reuse: bool,
    max_w: f32,
    base_px: f32,
    fonts: &Fonts,
    hooks: &mut dyn Hooks,
    wraps: &mut u32,
) -> (Vec<LaidBlock>, Size, Option<usize>) {
    let grown: isize = edits
        .iter()
        .map(|e| e.len as isize - e.old.len() as isize)
        .sum();
    let reuse = reuse && old_laid.len() as isize == new.len() as isize - grown;
    let ends: Vec<(usize, usize)> = edits
        .iter()
        .map(|e| if reuse { e.same_ends(new) } else { (0, 0) })
        .collect();
    let mut kept: Vec<Option<LaidBlock>> = old_laid.into_iter().map(Some).collect();
    let (mut y, mut widest) = (0.0f32, 0.0f32);
    let mut laid = Vec::with_capacity(new.len());
    let mut first = None;
    // `shift`: old index minus new index past the edits behind `e`.
    let (mut e, mut shift) = (0, 0isize);
    for (i, block) in new.iter().enumerate() {
        while e < edits.len() && i >= edits[e].at + edits[e].len {
            shift += edits[e].old.len() as isize - edits[e].len as isize;
            e += 1;
        }
        let old_at = |j: usize| (j as isize + shift) as usize;
        // The old piece in this place, and whether it is unchanged.
        let (old, same) = match edits.get(e).filter(|edit| i >= edit.at) {
            Some(edit) => {
                let (j, (head, tail)) = (i - edit.at, ends[e]);
                if j < head {
                    (Some(old_at(i)), true)
                } else if j >= edit.len - tail {
                    (
                        Some(old_at(edit.at + edit.old.len() - (edit.len - j))),
                        true,
                    )
                } else {
                    ((j < edit.old.len()).then(|| old_at(i)), false)
                }
            }
            None => (Some(old_at(i)), true),
        };
        let reused = old
            .filter(|_| reuse && same)
            .and_then(|o| kept.get_mut(o)?.take())
            .filter(|b| !b.stale);
        let mut item = reused.unwrap_or_else(|| {
            *wraps += 1;
            first.get_or_insert(i);
            let mut item = lay_block(block, max_w, base_px, fonts, hooks);
            // A block laid out again in place (the open block of a stream,
            // or after a resize) keeps its sideways scroll.
            if let Some(Some(old)) = old.and_then(|o| kept.get(o)) {
                item.scroll_x = old.scroll_x.min(item.max_scroll());
            }
            item
        });
        let (above, below) = margins(block);
        item.y = y + above;
        y = item.y + item.size.h + below;
        widest = widest.max(item.size.w);
        laid.push(item);
    }
    (laid, Size::new(widest.min(max_w), y), first)
}
