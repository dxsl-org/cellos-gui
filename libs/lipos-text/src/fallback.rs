// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Fonts found on demand: when no registered font or fallback draws a
//! character, a [`FallbackSource`] (the platform's font list) is asked for
//! one. A face it gives is added once and tried for later characters before
//! the source is asked again; a character it has nothing for is remembered,
//! so the source is asked at most once per character.

use alloc::boxed::Box;

use crate::font_atlas::GlyphAtlas;
use crate::fonts::{FontId, Fonts};
#[cfg(test)]
use crate::run::TextRun;

/// Characters remembered as having no font; the set starts over past this.
const MAX_MISSING: usize = 4096;

/// Font data a [`FallbackSource`] hands out.
///
/// The bytes live for the whole program: a platform reads each font file once
/// and keeps it for every [`Fonts`] that asks (several windows share it).
#[derive(Clone, Copy, Debug)]
pub struct FontData {
    /// The font file (TrueType, OpenType or a collection).
    pub bytes: &'static [u8],
    /// The face in the file (`0` unless it is a collection, `.ttc`).
    pub index: u32,
}

/// Where a [`Fonts`] finds a font for a character none of its fonts draws.
pub trait FallbackSource {
    /// A face that draws `c`, or `None`. Called when shaping meets `c` and no
    /// font has it yet, at most once per character for a `None` answer.
    fn font_for(&self, c: char) -> Option<FontData>;
}

/// Whether face `data` draws `c` (has a glyph for it); `false` when the data
/// is not a font.
pub fn font_covers(data: FontData, c: char) -> bool {
    GlyphAtlas::from_static_index(data.bytes, data.index).is_some_and(|a| a.glyph_id(c) != 0)
}

impl Fonts {
    /// Ask `source` for characters no font here draws (after the fallbacks
    /// of [`add_fallback`](Self::add_fallback)).
    pub fn set_fallback_source(&mut self, source: Box<dyn FallbackSource>) {
        self.source = Some(source);
        self.missing.get_mut().clear();
        #[cfg(feature = "color-glyphs")]
        self.no_emoji.get_mut().clear();
        self.runs.get_mut().clear();
    }

    /// The face that draws `c` among those the source gave, else a new one
    /// from the source; `None` when it has none.
    pub(crate) fn resolve_found(&self, c: char) -> Option<(FontId, u16)> {
        let found = self.found.borrow().clone();
        for font in found {
            let glyph = self.with(font, |a| a.glyph_id(c));
            if glyph != 0 {
                return Some((font, glyph));
            }
        }
        let source = self.source.as_ref()?;
        if self.missing.borrow().contains(&c) {
            return None;
        }
        let added = source.font_for(c).and_then(|data| self.add_found(data));
        let glyph = added.map_or(0, |font| self.with(font, |a| a.glyph_id(c)));
        if glyph == 0 {
            let mut missing = self.missing.borrow_mut();
            if missing.len() >= MAX_MISSING {
                missing.clear();
            }
            missing.insert(c);
            return None;
        }
        added.map(|font| (font, glyph))
    }

    /// For an emoji written with the emoji presentation selector (U+FE0F,
    /// "❤️"): a colour face that draws `c`, among those found or from the
    /// source, even when a text font has `c` too.
    #[cfg(feature = "color-glyphs")]
    pub(crate) fn resolve_emoji(&self, c: char) -> Option<FontId> {
        let colorful = |font: FontId| {
            self.with_face(font, |_, face, atlas| {
                face.is_some_and(crate::color::is_colorful) && atlas.glyph_id(c) != 0
            })
        };
        let found = self.found.borrow().clone();
        if let Some(font) = found.into_iter().find(|&f| colorful(f)) {
            return Some(font);
        }
        if self.no_emoji.borrow().contains(&c) {
            return None;
        }
        let data = self.source.as_ref()?.font_for(c);
        let font = data
            .and_then(|d| self.add_found(d))
            .filter(|&f| colorful(f));
        if font.is_none() {
            let mut none = self.no_emoji.borrow_mut();
            if none.len() >= MAX_MISSING {
                none.clear();
            }
            none.insert(c);
        }
        font
    }

    /// The face for `data`, added the first time it is seen; `None` if it
    /// cannot be parsed.
    fn add_found(&self, data: FontData) -> Option<FontId> {
        let key = (data.bytes.as_ptr() as usize, data.index);
        if let Some(&font) = self.by_data.borrow().get(&key) {
            return Some(font);
        }
        let atlas = GlyphAtlas::from_static_index(data.bytes, data.index)?;
        let font = self.push("fallback", Some(data.bytes), data.index, atlas);
        self.by_data.borrow_mut().insert(key, font);
        self.found.borrow_mut().push(font);
        Some(font)
    }
}

#[cfg(test)]
#[path = "fallback_tests.rs"]
mod tests;
