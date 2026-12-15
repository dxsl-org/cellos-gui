// SPDX-License-Identifier: MIT OR Apache-2.0
//! `IncrementalDoc`: a source with its parsed blocks, re-parsing only what an
//! edit can have changed.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use super::block::{Checkpoint, Parser};
use super::footnote::{self, Labels};
use super::Block;

/// A Markdown source and its blocks, kept equal to [`parse`](super::parse) of
/// the whole source while re-parsing as little as it can.
///
/// Parsing records checkpoints: line starts where every block before them is
/// final, whatever comes after. [`append`](Self::append) and
/// [`set`](Self::set) only change the source; [`update`](Self::update)
/// re-parses from the last checkpoint before the first changed byte, and
/// after an edit inside the text stops as soon as it reaches a checkpoint of
/// the old parse in the unchanged tail, reusing the blocks after it. A
/// streamed append re-parses only the open last block. When a footnote label
/// gains its first definition or loses its last, the blocks mentioning it
/// are built again too.
#[derive(Default)]
pub struct IncrementalDoc {
    source: String,
    blocks: Vec<Block>,
    /// Per block, the footnote labels it mentions.
    mentions: Vec<Vec<String>>,
    /// Every footnote label the blocks define.
    labels: Labels,
    /// Ascending by offset.
    checkpoints: Vec<Checkpoint>,
    /// First byte changed since the last parse; `None` when up to date.
    dirty_from: Option<usize>,
    /// Bytes at the end unchanged since the last parse, and that parse's
    /// source length.
    same_tail: usize,
    parsed_len: usize,
    changed: Range<usize>,
    replaced: usize,
    /// Blocks outside `changed` built again for their footnote references.
    refreshed: Vec<usize>,
    generation: u64,
    #[cfg(test)]
    reparsed: usize,
    /// Blocks built again for their footnote references, over all updates.
    #[cfg(test)]
    refreshes: usize,
}

impl IncrementalDoc {
    /// A document holding `source`, not parsed until [`update`](Self::update).
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            dirty_from: Some(0),
            ..Self::default()
        }
    }

    /// The source text.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Append to the source.
    pub fn append(&mut self, text: &str) {
        if !text.is_empty() {
            self.mark(self.source.len(), 0);
            self.source.push_str(text);
        }
    }

    /// Replace the source; returns whether it changed. Only the part between
    /// the text it shares with the old source at the start and at the end is
    /// re-parsed (plus the blocks that part can reach), so a caller rebuilding
    /// the whole string per streamed token or per edit stays incremental.
    pub fn set(&mut self, source: &str) -> bool {
        let (old, new) = (self.source.as_bytes(), source.as_bytes());
        if old == new {
            return false;
        }
        let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let room = old.len().min(new.len()) - prefix;
        let suffix = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        self.mark(prefix, suffix);
        self.source.clear();
        self.source.push_str(source);
        true
    }

    /// Record a change from byte `from` on that keeps the last `tail` bytes
    /// of the current source.
    fn mark(&mut self, from: usize, tail: usize) {
        let unchanged = match self.dirty_from {
            None => self.source.len(),
            Some(_) => self.same_tail,
        };
        self.same_tail = tail.min(unchanged);
        self.dirty_from = Some(self.dirty_from.map_or(from, |d| d.min(from)));
    }

    /// Bring the blocks up to date with the source; `false` if they were.
    pub fn update(&mut self) -> bool {
        let Some(dirty) = self.dirty_from.take() else {
            return false;
        };
        // Restart at the last checkpoint before the first change; one that
        // its own line closed blocks at needs that line unchanged.
        let mut at = self.checkpoints.partition_point(|c| c.offset <= dirty);
        while at > 0 {
            let c = self.checkpoints[at - 1];
            if c.fresh || self.source.as_bytes()[c.offset..dirty].contains(&b'\n') {
                break;
            }
            at -= 1;
        }
        let start = match at.checked_sub(1) {
            Some(i) => self.checkpoints[i],
            None => Checkpoint {
                offset: 0,
                blocks: 0,
                fresh: true,
            },
        };
        let (from, first) = (start.offset, start.blocks);
        // The old checkpoints in the unchanged tail, where the new parse may
        // stop and reuse the old blocks after them.
        let delta = self.source.len() as isize - self.parsed_len as isize;
        let moved = |offset: usize| (offset as isize + delta) as usize;
        let tail_from = self.parsed_len - self.same_tail;
        let in_tail = self.checkpoints.partition_point(|c| c.offset < tail_from);
        let stops: Vec<usize> = self.checkpoints[in_tail..]
            .iter()
            .map(|c| moved(c.offset))
            .filter(|&offset| offset >= from)
            .collect();
        let mut parser = Parser::run(&self.source, from, &stops);
        let stopped = parser.stopped;
        let mut mid_checkpoints = core::mem::take(&mut parser.checkpoints);
        if let Some(c) = mid_checkpoints.first_mut().filter(|c| c.offset == from) {
            c.fresh = start.fresh;
        }

        // Old blocks and checkpoints after the stop, moved.
        let (old_rest, rest_checkpoints) = match stopped {
            Some(stop) => {
                let old_stop = (stop as isize - delta) as usize;
                let i = self.checkpoints.partition_point(|c| c.offset < old_stop);
                let old_first = self.checkpoints[i].blocks;
                let rest: Vec<Checkpoint> = self.checkpoints[i + 1..]
                    .iter()
                    .map(|c| Checkpoint {
                        offset: moved(c.offset),
                        blocks: c.blocks - old_first,
                        fresh: c.fresh,
                    })
                    .collect();
                (old_first, rest)
            }
            None => (self.blocks.len(), Vec::new()),
        };
        let mut gone = Vec::new();
        for block in &self.blocks[first..old_rest] {
            footnote::defined_in(block, &mut gone);
        }
        // Every definition in source order: the blocks kept, then the new.
        let order = || {
            let mut order = Vec::new();
            self.blocks[..first]
                .iter()
                .for_each(|b| footnote::defined_in(b, &mut order));
            order.extend(parser.defined().map(String::from));
            self.blocks[old_rest..]
                .iter()
                .for_each(|b| footnote::defined_in(b, &mut order));
            order
        };
        let flipped = self
            .labels
            .recount(parser.defined(), gone.iter().map(String::as_str), order);
        let (mid, mid_mentions) = parser.into_blocks(&self.labels);
        self.replaced = old_rest - first;
        let mut tail: Vec<Block> = self.blocks.drain(old_rest..).collect();
        if delta != 0 {
            for block in &mut tail {
                shift(block, delta);
            }
        }
        self.blocks.truncate(first);
        self.blocks.extend(mid);
        self.mentions.splice(first..old_rest, mid_mentions);
        self.changed = first..self.blocks.len();
        let rest_base = self.blocks.len();
        self.blocks.extend(tail);
        self.refreshed = if flipped.is_empty() {
            Vec::new()
        } else {
            footnote::refresh(
                &self.source,
                &mut self.blocks,
                &self.mentions,
                self.changed.clone(),
                &self.labels,
                flipped,
            )
        };
        #[cfg(test)]
        {
            self.refreshes += self.refreshed.len();
        }

        self.checkpoints.truncate(at.saturating_sub(1));
        let rebase = |base: usize| {
            move |c: Checkpoint| Checkpoint {
                blocks: base + c.blocks,
                ..c
            }
        };
        self.checkpoints
            .extend(mid_checkpoints.into_iter().map(rebase(first)));
        self.checkpoints
            .extend(rest_checkpoints.into_iter().map(rebase(rest_base)));
        #[cfg(test)]
        {
            self.reparsed = stopped.unwrap_or(self.source.len()) - from;
        }
        self.parsed_len = self.source.len();
        self.same_tail = 0;
        self.generation += 1;
        true
    }

    /// The blocks as of the last [`update`](Self::update).
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Where an append makes the next update start parsing: a line start
    /// after the last final block.
    pub fn open_from(&self) -> usize {
        self.checkpoints.last().map_or(0, |c| c.offset)
    }

    /// The blocks the last update re-parsed (indices into
    /// [`blocks`](Self::blocks)); those before are unchanged, those after are
    /// unchanged but for their source ranges, except the
    /// [`refreshed`](Self::refreshed) ones.
    pub fn changed(&self) -> Range<usize> {
        self.changed.clone()
    }

    /// The blocks outside [`changed`](Self::changed) the last update built
    /// again (ascending indices into [`blocks`](Self::blocks)): their
    /// footnote references changed because a label started or stopped
    /// counting (its first definition came or its last went).
    pub fn refreshed(&self) -> &[usize] {
        &self.refreshed
    }

    /// How many blocks of the previous parse the [`changed`](Self::changed)
    /// ones replaced.
    pub fn replaced(&self) -> usize {
        self.replaced
    }

    /// Counts the updates that re-parsed something.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Source bytes the last update parsed.
    #[cfg(test)]
    pub(crate) fn reparsed(&self) -> usize {
        self.reparsed
    }

    /// Blocks built again for their footnote references, over all updates.
    #[cfg(test)]
    pub(crate) fn refreshes(&self) -> usize {
        self.refreshes
    }

    /// Walks over every footnote definition, over all updates.
    #[cfg(test)]
    pub(crate) fn label_scans(&self) -> usize {
        self.labels.scans
    }
}

fn shift(block: &mut Block, delta: isize) {
    let at = |o: usize| (o as isize + delta) as usize;
    block.source = at(block.source.start)..at(block.source.end);
    for child in &mut block.children {
        shift(child, delta);
    }
}
