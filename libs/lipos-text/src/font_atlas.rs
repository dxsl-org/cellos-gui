// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! `GlyphAtlas` — on-demand outline rasterization for Lipos.
//!
//! Uses ab_glyph with its no_std/libm backend. Bundled font data is borrowed;
//! only requested glyph bitmaps remain resident, not all font outlines.
//!
//! The bounded bitmap cache is keyed by `(glyph_id, px_bits)`; unsupported
//! scalars share one missing-glyph entry. Cached paints do not allocate.

use crate::typography::normalized_chars;
use ab_glyph::{point, Font, FontArc, FontRef, FontVec};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

// ─── Public types ────────────────────────────────────────────────────────────

/// Per-glyph layout and rasterization metrics.
///
/// Y axis is **math convention** (up = positive):
/// - `ymin` = bottom of bounding box relative to baseline (≤ 0 for descenders)
/// - top of bounding box = `ymin + height`
///
/// In screen coords (y-down): glyph_top_screen = `baseline_y - (ymin + height)`.
#[derive(Copy, Clone, Debug)]
pub struct GlyphMetrics {
    /// Horizontal offset from pen position to glyph left edge (pixels).
    pub xmin: i32,
    /// Distance from baseline to glyph bottom (math y-up; negative for descenders).
    pub ymin: i32,
    /// Rasterized bitmap width in pixels.
    pub width: usize,
    /// Rasterized bitmap height in pixels.
    pub height: usize,
    /// Advance width — how far to move the pen after this glyph.
    pub advance_width: f32,
}

// ─── GlyphAtlas ──────────────────────────────────────────────────────────────

struct CachedGlyph {
    metrics: GlyphMetrics,
    /// 1 byte per pixel, linear coverage (0 = transparent, 255 = solid).
    bitmap: Vec<u8>,
}

// A long-lived console or document must not retain every scalar/size ever seen.
const MAX_CACHED_GLYPHS: usize = 512;
const MAX_CACHE_BYTES: usize = 256 * 1024;
/// Largest font size in pixels; larger requests are clamped to it.
pub const MAX_FONT_PX: f32 = 128.0;
/// Coverage budget of one glyph bitmap; larger outlines are skipped.
const MAX_GLYPH_PIXELS: usize = 64 * 1024;

/// Whether `px` is drawn at its own size: finite, positive and at most
/// [`MAX_FONT_PX`].
pub fn supported_size(px: f32) -> bool {
    px.is_finite() && px > 0.0 && px <= MAX_FONT_PX
}

/// The size actually used for `px`: clamped to `MAX_FONT_PX`; 0 (draws and
/// measures nothing) for a non-finite or non-positive request. Sizes come from
/// layout arithmetic and app input, so they are normalized, never asserted.
pub(crate) fn usable_px(px: f32) -> f32 {
    if px.is_finite() && px > 0.0 {
        px.min(MAX_FONT_PX)
    } else {
        0.0
    }
}

/// Scalable outline rasterizer with an application-owned glyph bitmap cache.
///
/// Rasterized bitmaps are cached by `(codepoint, size_bits)` — repeated draws
/// for the same character at the same size are essentially free.
///
/// # Usage
/// ```
/// use lipos_text::font_atlas::GlyphAtlas;
///
/// let mut atlas = GlyphAtlas::from_static(lipos_fonts::INTER_REGULAR).expect("valid font");
/// let (metrics, bitmap) = atlas.rasterize('A', 16.0);
/// assert_eq!(bitmap.len(), metrics.width * metrics.height);
/// ```
pub struct GlyphAtlas {
    font: FontArc,
    units_per_em: f32,
    cache: BTreeMap<(u32, u32), CachedGlyph>,
    cache_bytes: usize,
}

impl GlyphAtlas {
    /// Load an owned copy of arbitrary TrueType/OpenType data.
    /// Bundled static assets should use `from_static` to avoid copying.
    pub fn new(font_bytes: &[u8]) -> Option<Self> {
        FontVec::try_from_vec(font_bytes.to_vec())
            .ok()
            .and_then(|font| Self::from_font(FontArc::new(font)))
    }

    /// Borrow embedded static data; no duplicate TTF buffer or eager outlines.
    pub fn from_static(font_bytes: &'static [u8]) -> Option<Self> {
        Self::from_static_index(font_bytes, 0)
    }

    /// [`from_static`](Self::from_static) for face `index` of a font
    /// collection (`.ttc`; `0` for a single font).
    pub fn from_static_index(font_bytes: &'static [u8], index: u32) -> Option<Self> {
        FontRef::try_from_slice_and_index(font_bytes, index)
            .ok()
            .and_then(|font| Self::from_font(FontArc::new(font)))
    }

    fn from_font(font: FontArc) -> Option<Self> {
        let units_per_em = font.units_per_em()?;
        Some(Self {
            font,
            units_per_em,
            cache: BTreeMap::new(),
            cache_bytes: 0,
        })
    }

    /// The font file's bytes, for the shaper.
    pub(crate) fn font_data(&self) -> &[u8] {
        self.font.font_data()
    }

    fn scale(&self, px: f32) -> f32 {
        // API sizes are pixels per em, whereas ab_glyph uses ascent-descent.
        px * self.font.height_unscaled() / self.units_per_em
    }

    /// Rasterize `c` at `px` pixels tall.
    ///
    /// Returns `(GlyphMetrics, coverage_bitmap)`.  The bitmap is 1 byte per pixel
    /// stored row-major, top-left origin, width × height bytes total.
    /// Repeated calls for the same `(c, px)` return the cached result.
    pub fn rasterize(&mut self, c: char, px: f32) -> (GlyphMetrics, &[u8]) {
        // Unsupported scalars share the font's missing-glyph cache entry.
        self.rasterize_glyph(self.glyph_id(c), px)
    }

    /// The glyph `c` maps to; `0` (the missing glyph) when the font lacks it.
    pub fn glyph_id(&self, c: char) -> u16 {
        self.font.glyph_id(c).0
    }

    /// Rasterize glyph `glyph` at `px` pixels tall, as [`rasterize`](Self::rasterize).
    pub fn rasterize_glyph(&mut self, glyph: u16, px: f32) -> (GlyphMetrics, &[u8]) {
        let px = usable_px(px);
        let key = (glyph as u32, px.to_bits());
        if !self.cache.contains_key(&key)
            && (self.cache.len() >= MAX_CACHED_GLYPHS || self.cache_bytes >= MAX_CACHE_BYTES)
        {
            self.cache.clear();
            self.cache_bytes = 0;
        }
        let font = &self.font;
        let scale = self.scale(px);
        let units_per_em = self.units_per_em;
        let cache_bytes = &mut self.cache_bytes;
        let g = self.cache.entry(key).or_insert_with(|| {
            let id = ab_glyph::GlyphId(glyph);
            let advance_width = font.h_advance_unscaled(id) * px / units_per_em;
            let mut metrics = GlyphMetrics {
                xmin: 0,
                ymin: 0,
                width: 0,
                height: 0,
                advance_width,
            };
            let mut bitmap = Vec::new();
            if px > 0.0 {
                if let Some(outlined) =
                    font.outline_glyph(id.with_scale_and_position(scale, point(0.0, 0.0)))
                {
                    let bounds = outlined.px_bounds();
                    metrics.xmin = bounds.min.x as i32;
                    metrics.ymin = -(bounds.max.y as i32);
                    metrics.width = bounds.width() as usize;
                    metrics.height = bounds.height() as usize;
                    let pixel_count = metrics
                        .width
                        .checked_mul(metrics.height)
                        .filter(|&count| count <= MAX_GLYPH_PIXELS);
                    if let Some(pixel_count) = pixel_count {
                        bitmap.resize(pixel_count, 0);
                        outlined.draw(|x, y, coverage| {
                            bitmap[y as usize * metrics.width + x as usize] =
                                (coverage * 255.0 + 0.5) as u8;
                        });
                    } else {
                        // A crafted or extreme outline: keep the advance, draw nothing.
                        metrics.width = 0;
                        metrics.height = 0;
                    }
                }
            }
            *cache_bytes += bitmap.len() + core::mem::size_of::<CachedGlyph>();
            CachedGlyph { metrics, bitmap }
        });
        (g.metrics, &g.bitmap)
    }

    /// Distance from baseline to the ascender line in screen pixels (positive, y-down).
    ///
    /// Use as: `baseline_screen_y = origin_y + atlas.ascender(px)`.
    pub fn ascender(&self, px: f32) -> f32 {
        let px = usable_px(px);
        self.font.ascent_unscaled() * px / self.units_per_em
    }

    /// Total line height (ascent − descent + line_gap) in pixels.
    pub fn line_height(&self, px: f32) -> f32 {
        let px = usable_px(px);
        (self.font.height_unscaled() + self.font.line_gap_unscaled()) * px / self.units_per_em
    }

    /// Horizontal advance without outlining or allocating.
    pub fn advance(&self, c: char, px: f32) -> f32 {
        let px = usable_px(px);
        self.font.h_advance_unscaled(self.font.glyph_id(c)) * px / self.units_per_em
    }

    /// Horizontal advance of glyph `glyph` at `px` pixels.
    pub fn glyph_advance(&self, glyph: u16, px: f32) -> f32 {
        let px = usable_px(px);
        self.font.h_advance_unscaled(ab_glyph::GlyphId(glyph)) * px / self.units_per_em
    }

    /// Pair adjustment between glyphs `left` and `right` at `px` pixels.
    pub fn glyph_kerning(&self, left: u16, right: u16, px: f32) -> f32 {
        let px = usable_px(px);
        self.font
            .kern_unscaled(ab_glyph::GlyphId(left), ab_glyph::GlyphId(right))
            * px
            / self.units_per_em
    }

    /// Pair adjustment in pixels; identical in measuring and painting.
    pub fn kerning(&self, left: char, right: char, px: f32) -> f32 {
        let px = usable_px(px);
        self.font
            .kern_unscaled(self.font.glyph_id(left), self.font.glyph_id(right))
            * px
            / self.units_per_em
    }

    /// Advance of one NFC-normalized line, including pair kerning.
    pub fn measure(&self, text: &str, px: f32) -> f32 {
        let mut width = 0.0;
        let mut previous = None;
        for c in normalized_chars(text) {
            if let Some(left) = previous {
                width += self.kerning(left, c, px);
            }
            width += self.advance(c, px);
            previous = Some(c);
        }
        width
    }
}

pub(crate) fn round_pixel(value: f32) -> i32 {
    if value >= 0.0 {
        (value + 0.5) as i32
    } else {
        (value - 0.5) as i32
    }
}

pub(crate) fn blend_coverage(destination: &mut [u8], color: [u8; 4], alpha: u32) {
    if alpha == 255 {
        destination.copy_from_slice(&[color[0], color[1], color[2], 255]);
        return;
    }
    let inverse = 255 - alpha;
    let destination_alpha = destination[3] as u32;
    if destination_alpha == 255 {
        for channel in 0..3 {
            destination[channel] =
                ((color[channel] as u32 * alpha + destination[channel] as u32 * inverse + 127)
                    / 255) as u8;
        }
        return;
    }
    let alpha_numerator = alpha * 255 + destination_alpha * inverse;
    for channel in 0..3 {
        destination[channel] = ((color[channel] as u32 * alpha * 255
            + destination[channel] as u32 * destination_alpha * inverse
            + alpha_numerator / 2)
            / alpha_numerator) as u8;
    }
    destination[3] = ((alpha_numerator + 127) / 255) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_composes_straight_alpha_without_dark_fringes() {
        let color = [30, 90, 210, 255];
        let mut transparent = [0, 0, 0, 0];
        blend_coverage(&mut transparent, color, 128);
        assert_eq!(transparent, [30, 90, 210, 128]);
        let mut opaque = [255, 255, 255, 255];
        blend_coverage(&mut opaque, color, 128);
        assert_eq!(opaque, [142, 172, 232, 255]);
        blend_coverage(&mut opaque, color, 255);
        assert_eq!(opaque, color);
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use lipos_fonts::INTER_REGULAR;

    #[test]
    fn long_unicode_stream_reclaims_cache_and_shares_missing_glyph() {
        let mut atlas = GlyphAtlas::from_static(INTER_REGULAR).unwrap();
        for value in 0x20..0x2000 {
            if let Some(c) = char::from_u32(value) {
                atlas.rasterize(c, 16.0);
                assert!(atlas.cache.len() <= MAX_CACHED_GLYPHS);
                assert!(atlas.cache_bytes < MAX_CACHE_BYTES + 4096);
            }
        }
        atlas.cache.clear();
        atlas.cache_bytes = 0;
        for value in 0xf0000..0xf1000 {
            atlas.rasterize(char::from_u32(value).unwrap(), 16.0);
        }
        assert_eq!(atlas.cache.len(), 1);
        let (metrics, bitmap) = atlas.rasterize('ế', 16.0);
        assert!(metrics.width > 0 && metrics.height > 0);
        assert!(bitmap
            .iter()
            .any(|&coverage| coverage > 0 && coverage < 255));
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;
    use lipos_fonts::INTER_REGULAR;

    #[test]
    fn invalid_sizes_draw_and_measure_nothing() {
        let mut atlas = GlyphAtlas::from_static(INTER_REGULAR).unwrap();
        for px in [0.0, -1.0, f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
            let (metrics, bitmap) = atlas.rasterize('A', px);
            assert!(bitmap.is_empty() && metrics.advance_width == 0.0, "{px}");
            assert_eq!(atlas.measure("Abc", px), 0.0);
            assert_eq!(atlas.line_height(px), 0.0);
        }
    }

    #[test]
    fn oversized_requests_render_at_the_maximum_size() {
        let mut atlas = GlyphAtlas::from_static(INTER_REGULAR).unwrap();
        let huge = atlas.rasterize('A', 100_000.0).0.width;
        assert_eq!(huge, atlas.rasterize('A', MAX_FONT_PX).0.width);
        assert_eq!(
            atlas.measure("A", 100_000.0),
            atlas.measure("A", MAX_FONT_PX)
        );
    }

    #[test]
    fn maximum_size_glyphs_stay_within_the_bitmap_budget() {
        let mut atlas = GlyphAtlas::from_static(INTER_REGULAR).unwrap();
        let (metrics, bitmap) = atlas.rasterize('ế', MAX_FONT_PX);
        assert_eq!(bitmap.len(), metrics.width * metrics.height);
        assert!(bitmap.len() <= 64 * 1024);
    }
}
