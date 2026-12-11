// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! [`Fonts`]: the font registry layout and paint share. Bundled faces have
//! fixed ids and load on first use; apps register more and name fallbacks.
//! Text is shaped into a [`TextRun`](crate::run::TextRun) that any backend
//! can draw from glyph ids.

use alloc::{string::String, vec::Vec};
use core::cell::RefCell;

use lipos_fonts::{
    INTER_ITALIC, INTER_REGULAR, INTER_SEMIBOLD, INTER_SEMIBOLD_ITALIC, JETBRAINS_MONO_BOLD,
    JETBRAINS_MONO_REGULAR,
};

use crate::font_atlas::GlyphAtlas;

/// A font in a [`Fonts`] registry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontId(pub u16);

impl FontId {
    /// Inter Regular, the UI face.
    pub const UI: Self = Self(0);
    /// Inter SemiBold.
    pub const UI_SEMIBOLD: Self = Self(1);
    /// Inter Italic.
    pub const UI_ITALIC: Self = Self(2);
    /// Inter SemiBold Italic.
    pub const UI_SEMIBOLD_ITALIC: Self = Self(3);
    /// JetBrains Mono Regular, for code and terminals.
    pub const MONO: Self = Self(4);
    /// JetBrains Mono Bold.
    pub const MONO_BOLD: Self = Self(5);
}

const BUNDLED_NAMES: [&str; 6] = [
    "ui",
    "ui-semibold",
    "ui-italic",
    "ui-semibold-italic",
    "mono",
    "mono-bold",
];

const BUNDLED: [&[u8]; 6] = [
    INTER_REGULAR,
    INTER_SEMIBOLD,
    INTER_ITALIC,
    INTER_SEMIBOLD_ITALIC,
    JETBRAINS_MONO_REGULAR,
    JETBRAINS_MONO_BOLD,
];

struct Entry {
    name: String,
    /// Bundled bytes, parsed on first use.
    bytes: Option<&'static [u8]>,
    atlas: RefCell<Option<GlyphAtlas>>,
    /// `false` for a bundled id left out of [`Fonts::with_faces`].
    present: bool,
}

/// The fonts an app draws with: the bundled faces at fixed [`FontId`]s,
/// fonts the app registers, and an ordered fallback list for characters a
/// font lacks. Glyph bitmaps are cached inside, bounded per font.
///
/// ```
/// use lipos_text::fonts::{FontId, Fonts};
///
/// let fonts = Fonts::new();
/// let run = fonts.shape("Tiếng Việt", FontId::UI, 16.0);
/// assert_eq!(run.width, fonts.measure("Tiếng Việt", FontId::UI, 16.0));
/// ```
pub struct Fonts {
    entries: Vec<Entry>,
    fallback: Vec<FontId>,
    /// Where an unknown or absent id draws.
    default: usize,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    /// The bundled faces, none loaded yet.
    pub fn new() -> Self {
        let entries = BUNDLED_NAMES
            .iter()
            .zip(BUNDLED)
            .map(|(name, bytes)| Entry {
                name: String::from(*name),
                bytes: Some(bytes),
                atlas: RefCell::new(None),
                present: true,
            })
            .collect();
        Self {
            entries,
            fallback: Vec::new(),
            default: 0,
        }
    }

    /// Only `faces`, each at its bundled id ([`FontId::UI`] …
    /// [`FontId::MONO_BOLD`]), for a program that should link only the faces
    /// it draws (`Fonts::new` links all six):
    /// `Fonts::with_faces(&[(FontId::MONO, lipos_fonts::JETBRAINS_MONO_REGULAR)])`.
    /// A bundled id left out draws with the first face given. `None` if
    /// `faces` is empty, names an id past the bundled ones, or holds data
    /// that cannot be parsed.
    pub fn with_faces(faces: &[(FontId, &'static [u8])]) -> Option<Self> {
        let mut entries: Vec<Entry> = BUNDLED_NAMES
            .iter()
            .map(|name| Entry {
                name: String::from(*name),
                bytes: None,
                atlas: RefCell::new(None),
                present: false,
            })
            .collect();
        for &(id, bytes) in faces {
            let entry = entries.get_mut(id.0 as usize)?;
            *entry.atlas.get_mut() = Some(GlyphAtlas::from_static(bytes)?);
            entry.bytes = Some(bytes);
            entry.present = true;
        }
        Some(Self {
            entries,
            fallback: Vec::new(),
            default: faces.first()?.0 .0 as usize,
        })
    }

    /// Register a TrueType/OpenType font under `name` (a later font of the
    /// same name wins in [`by_name`](Self::by_name)); `None` if it cannot be
    /// parsed.
    pub fn register(&mut self, name: &str, bytes: &[u8]) -> Option<FontId> {
        let atlas = GlyphAtlas::new(bytes)?;
        Some(self.push(name, None, atlas))
    }

    /// [`register`](Self::register) for data that lives for the whole program
    /// (no copy).
    pub fn register_static(&mut self, name: &str, bytes: &'static [u8]) -> Option<FontId> {
        let atlas = GlyphAtlas::from_static(bytes)?;
        Some(self.push(name, Some(bytes), atlas))
    }

    fn push(&mut self, name: &str, bytes: Option<&'static [u8]>, atlas: GlyphAtlas) -> FontId {
        let id = FontId(u16::try_from(self.entries.len()).unwrap_or(u16::MAX));
        self.entries.push(Entry {
            name: String::from(name),
            bytes,
            atlas: RefCell::new(Some(atlas)),
            present: true,
        });
        id
    }

    /// The font registered last under `name` (bundled: `ui`, `ui-semibold`,
    /// `ui-italic`, `ui-semibold-italic`, `mono`, `mono-bold`).
    pub fn by_name(&self, name: &str) -> Option<FontId> {
        let at = self
            .entries
            .iter()
            .rposition(|e| e.present && e.name == name)?;
        Some(FontId(at as u16))
    }

    /// Try `font` for characters other fonts lack, after the fallbacks added
    /// before it.
    pub fn add_fallback(&mut self, font: FontId) {
        let present = self.entries.get(font.0 as usize).is_some_and(|e| e.present);
        if present && !self.fallback.contains(&font) {
            self.fallback.push(font);
        }
    }

    /// Run `f` on the atlas of `font` (an unknown or absent id is the default
    /// face: the UI face, or the first of [`with_faces`](Self::with_faces)).
    pub(crate) fn with<R>(&self, font: FontId, f: impl FnOnce(&mut GlyphAtlas) -> R) -> R {
        let entry = self
            .entries
            .get(font.0 as usize)
            .filter(|e| e.present)
            .unwrap_or(&self.entries[self.default]);
        let mut atlas = entry.atlas.borrow_mut();
        let atlas = atlas.get_or_insert_with(|| {
            let bytes = entry
                .bytes
                .expect("registered fonts are parsed when registered");
            GlyphAtlas::from_static(bytes).expect("bundled fonts are valid")
        });
        f(atlas)
    }

    /// The font and glyph that draw `c` when `font` is asked for: `font`
    /// itself, else the first fallback that has `c`, else `font`'s missing glyph.
    pub(crate) fn resolve(&self, c: char, font: FontId) -> (FontId, u16) {
        let glyph = self.with(font, |a| a.glyph_id(c));
        if glyph != 0 {
            return (font, glyph);
        }
        for &other in &self.fallback {
            let glyph = self.with(other, |a| a.glyph_id(c));
            if glyph != 0 {
                return (other, glyph);
            }
        }
        (font, 0)
    }

    /// Distance from a line's top to its baseline at `px` pixels.
    pub fn ascent(&self, font: FontId, px: f32) -> f32 {
        self.with(font, |a| a.ascender(px))
    }

    /// Line box height at `px` pixels.
    pub fn line_height(&self, font: FontId, px: f32) -> f32 {
        self.with(font, |a| a.line_height(px))
    }

    /// Advance width of `c` in `font` at `px` pixels (from the fallback font
    /// that draws it, if `font` lacks it): for layouts that place characters
    /// one by one. Add [`kerning`](Self::kerning) between neighbours.
    pub fn advance(&self, font: FontId, c: char, px: f32) -> f32 {
        let (f, glyph) = self.resolve(c, font);
        self.with(f, |a| a.glyph_advance(glyph, px))
    }

    /// Kerning between `left` and `right` in `font` at `px` pixels; zero when
    /// they come from different fonts (one is a fallback), as
    /// [`shape`](Self::shape) does.
    pub fn kerning(&self, font: FontId, left: char, right: char, px: f32) -> f32 {
        let ((lf, lg), (rf, rg)) = (self.resolve(left, font), self.resolve(right, font));
        if lf != rf {
            return 0.0;
        }
        self.with(lf, |a| a.glyph_kerning(lg, rg, px))
    }

    /// Advance width of `text` in `font` at `px` pixels: the width of
    /// [`shape`](Self::shape)'s run, without building it.
    pub fn measure(&self, text: &str, font: FontId, px: f32) -> f32 {
        self.each_glyph(text, font, px, 0.0, |_| {})
    }
}
