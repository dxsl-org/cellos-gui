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

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;

use crate::fonts::FontId;
use crate::run::{ShapedGlyph, TextRun};

/// Bytes of text and glyphs both generations hold at most.
const BUDGET: usize = 512 * 1024;
/// Text longer than this is shaped every time, not cached.
pub(crate) const MAX_CACHED_TEXT: usize = 1024;

/// What a run was shaped from: font, size and spacing bits, and a hash of
/// the text (the text itself is kept in the entry and compared).
type Key = (u16, u32, u32, u64);

#[derive(Default)]
pub(crate) struct RunCache {
    new: BTreeMap<Key, (String, Rc<TextRun>)>,
    old: BTreeMap<Key, (String, Rc<TextRun>)>,
    bytes: usize,
    pub(crate) hits: u64,
    pub(crate) misses: u64,
}

pub(crate) fn key(text: &str, font: FontId, px: f32, spacing: f32) -> Key {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    (font.0, px.to_bits(), spacing.to_bits(), hash)
}

impl RunCache {
    pub(crate) fn get(&mut self, key: &Key, text: &str) -> Option<Rc<TextRun>> {
        let found = match self.new.get(key) {
            Some((t, run)) if t == text => Some(Rc::clone(run)),
            _ => None,
        };
        if found.is_some() {
            self.hits += 1;
            return found;
        }
        match self.old.remove(key) {
            Some((t, run)) if t == text => {
                self.hits += 1;
                self.insert(*key, t, Rc::clone(&run));
                Some(run)
            }
            _ => {
                self.misses += 1;
                None
            }
        }
    }

    pub(crate) fn insert(&mut self, key: Key, text: String, run: Rc<TextRun>) {
        let size = text.len()
            + run.glyphs.len() * core::mem::size_of::<ShapedGlyph>()
            + core::mem::size_of::<TextRun>()
            + 64;
        if self.bytes + size > BUDGET / 2 {
            self.old = core::mem::take(&mut self.new);
            self.bytes = 0;
        }
        self.bytes += size;
        self.new.insert(key, (text, run));
    }

    pub(crate) fn clear(&mut self) {
        self.new.clear();
        self.old.clear();
        self.bytes = 0;
    }
}
