// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! A bounded cache of shaped runs, so text drawn every frame (labels, the
//! visible words of a document) is shaped once.
//!
//! Two generations approximate least-recently-used: lookups hit either; a hit
//! in the old one moves the run to the new one; when the new one reaches half
//! the budget it becomes the old one and the old one is dropped. Runs used
//! every frame therefore survive, at most `BUDGET` bytes stay resident.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use core::ops::Range;

use crate::fonts::FontId;
use crate::run::{BidiRun, ShapedGlyph, TextRun};

/// Bytes of text and glyphs both generations hold at most.
const BUDGET: usize = 512 * 1024;
/// Text longer than this is shaped every time, not cached.
pub(crate) const MAX_CACHED_TEXT: usize = 1024;

/// What a run was shaped from: font, size and spacing bits, a hash of the
/// text, how its direction was set and a hash of the level runs a caller
/// gave (see `run/shaping.rs`). The text and level runs themselves are kept
/// in the entry and compared, so a hash collision is a miss.
type Key = (u16, u32, u32, u64, u8, u64);

/// A cached run with what it was shaped from: the text and the level runs
/// the caller gave (`(end, level)` each; empty when the run resolved its own).
struct Entry {
    text: String,
    levels: Box<[(u32, u8)]>,
    run: Rc<TextRun>,
}

impl Entry {
    fn is(&self, text: &str, levels: &[(Range<usize>, u8)]) -> bool {
        self.text == text
            && self.levels.len() == levels.len()
            && self
                .levels
                .iter()
                .zip(levels)
                .all(|(&(end, l), (range, level))| end as usize == range.end && l == *level)
    }
}

#[derive(Default)]
pub(crate) struct RunCache {
    new: BTreeMap<Key, Entry>,
    old: BTreeMap<Key, Entry>,
    bytes: usize,
    pub(crate) hits: u64,
    pub(crate) misses: u64,
}

pub(crate) fn key(text: &str, font: FontId, px: f32, spacing: f32, mode: u8, levels: u64) -> Key {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    (font.0, px.to_bits(), spacing.to_bits(), hash, mode, levels)
}

impl RunCache {
    /// The run cached under `key` for `text` shaped with level runs
    /// `levels` (empty: levels it resolved itself).
    pub(crate) fn get(
        &mut self,
        key: &Key,
        text: &str,
        levels: &[(Range<usize>, u8)],
    ) -> Option<Rc<TextRun>> {
        if let Some(entry) = self.new.get(key).filter(|e| e.is(text, levels)) {
            self.hits += 1;
            return Some(Rc::clone(&entry.run));
        }
        match self.old.remove(key) {
            Some(entry) if entry.is(text, levels) => {
                self.hits += 1;
                let run = Rc::clone(&entry.run);
                self.put(*key, entry);
                Some(run)
            }
            _ => {
                self.misses += 1;
                None
            }
        }
    }

    pub(crate) fn insert(
        &mut self,
        key: Key,
        text: String,
        levels: &[(Range<usize>, u8)],
        run: Rc<TextRun>,
    ) {
        let levels = levels.iter().map(|(r, l)| (r.end as u32, *l)).collect();
        self.put(key, Entry { text, levels, run });
    }

    fn put(&mut self, key: Key, entry: Entry) {
        let run = &entry.run;
        let size = entry.text.len()
            + entry.levels.len() * core::mem::size_of::<(u32, u8)>()
            + run.glyphs.len() * core::mem::size_of::<ShapedGlyph>()
            + run.bidi_runs.len() * core::mem::size_of::<BidiRun>()
            + core::mem::size_of::<TextRun>()
            + 64;
        if self.bytes + size > BUDGET / 2 {
            self.old = core::mem::take(&mut self.new);
            self.bytes = 0;
        }
        self.bytes += size;
        self.new.insert(key, entry);
    }

    pub(crate) fn clear(&mut self) {
        self.new.clear();
        self.old.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_needs_the_same_level_runs_not_just_their_hash() {
        let mut cache = RunCache::default();
        let key = key("ab", FontId::UI, 16.0, 0.0, 4, 7);
        let run = Rc::new(TextRun::default());
        cache.insert(key, String::from("ab"), &[(0..1, 0), (1..2, 1)], run);
        assert!(cache.get(&key, "ab", &[(0..1, 0), (1..2, 1)]).is_some());
        // Another level run list under the same hash: a miss.
        assert!(cache.get(&key, "ab", &[(0..2, 1)]).is_none());
        assert!(cache.get(&key, "ab", &[(0..1, 1), (1..2, 0)]).is_none());
    }
}
