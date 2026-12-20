// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! [`Fonts`]: the font registry layout and paint share. Bundled faces have
//! fixed ids and load on first use; apps register more and name fallbacks.
//! Text is shaped into a [`TextRun`](crate::run::TextRun) that any backend
//! can draw from glyph ids.

use alloc::{
    boxed::Box,
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};
use core::cell::{OnceCell, RefCell};

use harfrust::{Font, Script, ShapePlan};

use lipos_fonts::{
    INTER_ITALIC, INTER_REGULAR, INTER_SEMIBOLD, INTER_SEMIBOLD_ITALIC, JETBRAINS_MONO_BOLD,
    JETBRAINS_MONO_REGULAR,
};

use crate::cache::RunCache;
use crate::fallback::FallbackSource;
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

/// What a shaping plan is for: entry index, script and direction (`true`:
/// right to left).
pub(crate) type PlanKey = (usize, Option<Script>, bool);

struct Entry {
    name: String,
    /// Bundled bytes, parsed on first use.
    bytes: Option<&'static [u8]>,
    /// The face's index in its file (a font collection holds several).
    index: u32,
    atlas: RefCell<Option<GlyphAtlas>>,
    /// The shaper's view of the font, built on first shaping and kept (it
    /// caches the font's layout tables). A font registered by copy gives it
    /// a second copy of its bytes.
    face: OnceCell<Option<Font>>,
    /// Colour glyphs drawn so far.
    #[cfg(feature = "color-glyphs")]
    color: RefCell<crate::color::ColorCache>,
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
    /// Behind a `RefCell` because a [`FallbackSource`] adds faces while text
    /// is shaped through `&self`; never borrowed across a call that adds.
    entries: RefCell<Vec<Entry>>,
    fallback: Vec<FontId>,
    /// Where an unknown or absent id draws.
    default: usize,
    /// Shaped runs; cleared whenever the fonts that resolve text change.
    pub(crate) runs: RefCell<RunCache>,
    /// Shaping plans; a plan holds the font's compiled feature lookups and
    /// does not borrow it.
    pub(crate) plans: RefCell<BTreeMap<PlanKey, ShapePlan>>,
    /// Asked for characters no font here draws (see `fallback.rs`).
    pub(crate) source: Option<Box<dyn FallbackSource>>,
    /// Faces the source gave, tried after `fallback`, in the order found.
    pub(crate) found: RefCell<Vec<FontId>>,
    /// The face each `(bytes address, index)` the source gave was added as.
    pub(crate) by_data: RefCell<BTreeMap<(usize, u32), FontId>>,
    /// Characters the source had no font for (bounded, see `fallback.rs`).
    pub(crate) missing: RefCell<BTreeSet<char>>,
    /// Characters with no colour face, for emoji presentation (bounded).
    #[cfg(feature = "color-glyphs")]
    pub(crate) no_emoji: RefCell<BTreeSet<char>>,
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
                index: 0,
                atlas: RefCell::new(None),
                face: OnceCell::new(),
                #[cfg(feature = "color-glyphs")]
                color: RefCell::default(),
                present: true,
            })
            .collect();
        Self::from_entries(entries, 0)
    }

    fn from_entries(entries: Vec<Entry>, default: usize) -> Self {
        Self {
            entries: RefCell::new(entries),
            fallback: Vec::new(),
            default,
            runs: RefCell::default(),
            plans: RefCell::default(),
            source: None,
            found: RefCell::default(),
            by_data: RefCell::default(),
            missing: RefCell::default(),
            #[cfg(feature = "color-glyphs")]
            no_emoji: RefCell::default(),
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
                index: 0,
                atlas: RefCell::new(None),
                face: OnceCell::new(),
                #[cfg(feature = "color-glyphs")]
                color: RefCell::default(),
                present: false,
            })
            .collect();
        for &(id, bytes) in faces {
            let entry = entries.get_mut(id.0 as usize)?;
            *entry.atlas.get_mut() = Some(GlyphAtlas::from_static(bytes)?);
            entry.bytes = Some(bytes);
            entry.present = true;
        }
        Some(Self::from_entries(entries, faces.first()?.0 .0 as usize))
    }

    /// Register a TrueType/OpenType font under `name` (a later font of the
    /// same name wins in [`by_name`](Self::by_name)); `None` if it cannot be
    /// parsed.
    pub fn register(&mut self, name: &str, bytes: &[u8]) -> Option<FontId> {
        let atlas = GlyphAtlas::new(bytes)?;
        self.runs.get_mut().clear();
        Some(self.push(name, None, 0, atlas))
    }

    /// [`register`](Self::register) for data that lives for the whole program
    /// (no copy).
    pub fn register_static(&mut self, name: &str, bytes: &'static [u8]) -> Option<FontId> {
        let atlas = GlyphAtlas::from_static(bytes)?;
        self.runs.get_mut().clear();
        Some(self.push(name, Some(bytes), 0, atlas))
    }

    /// Adds a face (through `&self`: a fallback source adds faces while text
    /// is shaped). Callers clear the run cache when existing runs could change.
    pub(crate) fn push(
        &self,
        name: &str,
        bytes: Option<&'static [u8]>,
        index: u32,
        atlas: GlyphAtlas,
    ) -> FontId {
        let mut entries = self.entries.borrow_mut();
        let id = FontId(u16::try_from(entries.len()).unwrap_or(u16::MAX));
        entries.push(Entry {
            name: String::from(name),
            bytes,
            index,
            atlas: RefCell::new(Some(atlas)),
            face: OnceCell::new(),
            #[cfg(feature = "color-glyphs")]
            color: RefCell::default(),
            present: true,
        });
        id
    }

    /// The font registered last under `name` (bundled: `ui`, `ui-semibold`,
    /// `ui-italic`, `ui-semibold-italic`, `mono`, `mono-bold`).
    pub fn by_name(&self, name: &str) -> Option<FontId> {
        let at = self
            .entries
            .borrow()
            .iter()
            .rposition(|e| e.present && e.name == name)?;
        Some(FontId(at as u16))
    }

    /// Try `font` for characters other fonts lack, after the fallbacks added
    /// before it.
    pub fn add_fallback(&mut self, font: FontId) {
        let present = self
            .entries
            .get_mut()
            .get(font.0 as usize)
            .is_some_and(|e| e.present);
        if present && !self.fallback.contains(&font) {
            self.fallback.push(font);
            self.runs.get_mut().clear();
        }
    }

    /// Canonical [`FontId`] that `font` resolves to (falls back to the default
    /// face for unknown or absent ids).
    pub fn resolved_font(&self, font: FontId) -> FontId {
        let entries = self.entries.borrow();
        FontId(self.entry_index(&entries, font) as u16)
    }

    /// Rasterize `glyph` of `font` at `px` and pass its metrics and R8
    /// coverage bitmap to `f`.
    ///
    /// # Panics
    ///
    /// Holds an internal `RefCell` borrow on the resolved face's glyph atlas
    /// while invoking `f`; `f` must not re-enter methods on the same `Fonts`
    /// instance.
    pub fn glyph_mask<R>(
        &self,
        font: FontId,
        glyph: u16,
        px: f32,
        f: impl FnOnce(crate::font_atlas::GlyphMetrics, &[u8]) -> R,
    ) -> R {
        self.with(font, |atlas| {
            let (metrics, bitmap) = atlas.rasterize_glyph(glyph, px);
            f(metrics, bitmap)
        })
    }

    /// `glyph` of `font` drawn in colour at `px`, from the font's cache.
    #[cfg(feature = "color-glyphs")]
    pub fn color_glyph(
        &self,
        font: FontId,
        glyph: u16,
        px: f32,
    ) -> Option<alloc::rc::Rc<crate::color::ColorImage>> {
        self.color_image(font, glyph, px)
    }

    /// Run `f` on the atlas of `font` (an unknown or absent id is the default
    /// face: the UI face, or the first of [`with_faces`](Self::with_faces)).
    pub(crate) fn with<R>(&self, font: FontId, f: impl FnOnce(&mut GlyphAtlas) -> R) -> R {
        let entries = self.entries.borrow();
        let entry = &entries[self.entry_index(&entries, font)];
        let mut atlas = entry.atlas.borrow_mut();
        f(Self::loaded(entry, &mut atlas))
    }

    /// Run `f` with the entry index `font` draws from (as [`with`](Self::with)
    /// resolves it), its shaper font (`None` if the shaper cannot read it) and
    /// its atlas.
    pub(crate) fn with_face<R>(
        &self,
        font: FontId,
        f: impl FnOnce(usize, Option<&Font>, &GlyphAtlas) -> R,
    ) -> R {
        let entries = self.entries.borrow();
        let index = self.entry_index(&entries, font);
        let entry = &entries[index];
        let mut atlas = entry.atlas.borrow_mut();
        let atlas = Self::loaded(entry, &mut atlas);
        let face = entry.face.get_or_init(|| match entry.bytes {
            Some(bytes) => Font::new(bytes, entry.index),
            None => Font::new(atlas.font_data().to_vec(), 0),
        });
        f(index, face.as_ref(), atlas)
    }

    /// `glyph` of `font` drawn in colour at `px`, from the font's cache.
    #[cfg(feature = "color-glyphs")]
    pub(crate) fn color_image(
        &self,
        font: FontId,
        glyph: u16,
        px: f32,
    ) -> Option<alloc::rc::Rc<crate::color::ColorImage>> {
        let px = crate::font_atlas::usable_px(px);
        self.with_face(font, |index, face, _| {
            let face = face?;
            let entries = self.entries.borrow();
            let mut cache = entries[index].color.borrow_mut();
            cache.image(face, glyph, px)
        })
    }

    fn entry_index(&self, entries: &[Entry], font: FontId) -> usize {
        let index = font.0 as usize;
        match entries.get(index) {
            Some(e) if e.present => index,
            _ => self.default,
        }
    }

    fn loaded<'e>(entry: &Entry, atlas: &'e mut Option<GlyphAtlas>) -> &'e mut GlyphAtlas {
        atlas.get_or_insert_with(|| {
            let bytes = entry
                .bytes
                .expect("registered fonts are parsed when registered");
            GlyphAtlas::from_static_index(bytes, entry.index)
                .expect("faces are checked before they are added")
        })
    }

    /// The font and glyph that draw `c` when `font` is asked for: `font`
    /// itself, else the first fallback that has `c`, else a face the
    /// fallback source finds, else `font`'s missing glyph.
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
        self.resolve_found(c).unwrap_or((font, 0))
    }

    /// Distance from a line's top to its baseline at `px` pixels.
    pub fn ascent(&self, font: FontId, px: f32) -> f32 {
        self.with(font, |a| a.ascender(px))
    }

    /// Line box height at `px` pixels.
    pub fn line_height(&self, font: FontId, px: f32) -> f32 {
        self.with(font, |a| a.line_height(px))
    }

    /// Advance width of `c` alone in `font` at `px` pixels (from the fallback
    /// font that draws it, if `font` lacks it), for layouts that place
    /// characters one by one. Add [`kerning`](Self::kerning) between
    /// neighbours; contextual shaping (ligatures, marks) is only in
    /// [`shape`](Self::shape).
    pub fn advance(&self, font: FontId, c: char, px: f32) -> f32 {
        let mut buf = [0; 4];
        self.measure(c.encode_utf8(&mut buf), font, px)
    }

    /// How much shaping `left` and `right` together moves `right` (kerning)
    /// in `font` at `px` pixels; zero when they come from different fonts.
    pub fn kerning(&self, font: FontId, left: char, right: char, px: f32) -> f32 {
        let mut pair = String::new();
        pair.push(left);
        pair.push(right);
        self.measure(&pair, font, px) - self.advance(font, left, px) - self.advance(font, right, px)
    }

    /// Advance width of `text` in `font` at `px` pixels: the width of
    /// [`shape`](Self::shape)'s run.
    pub fn measure(&self, text: &str, font: FontId, px: f32) -> f32 {
        self.shape_cached(text, font, px, 0.0).width
    }
}
