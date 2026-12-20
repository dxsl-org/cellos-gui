// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Colour glyphs (emoji): `COLR` paint graphs (version 0 layers and version 1
//! gradients, transforms and compositing) and embedded bitmaps (`CBDT`,
//! `sbix`), drawn into premultiplied BGRA images at a size and cached per
//! font. A colour glyph draws in its own colours, not the text colour.

mod bitmap;
mod brush;
mod paint;

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::model::glyph::bitmap::BitmapStrikes;
use read_fonts::model::glyph::GlyphSourceOrder;
use read_fonts::types::GlyphId;

/// Longest side of a colour glyph image, pixels.
const MAX_SIDE: u32 = 512;
/// Bytes of images one font keeps; past it the cache starts over.
const BUDGET: usize = 4 * 1024 * 1024;

/// A colour glyph drawn at one size.
pub struct ColorImage {
    /// Left edge from the pen position, pixels.
    pub left: i32,
    /// Top edge from the baseline, pixels (down is positive).
    pub top: i32,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Premultiplied BGRA, row after row.
    pub bgra: Vec<u8>,
}

/// The colour bitmap strikes (`sbix`, `CBDT`; not monochrome `EBDT`).
fn color_strikes(face: &Font) -> BitmapStrikes<'_> {
    face.bitmap_strikes_with(GlyphSourceOrder::COLOR_BITMAPS)
}

/// Whether `face` has colour data at all (checked before each glyph).
pub(crate) fn is_colorful(face: &Font) -> bool {
    !face.color_glyphs().is_empty() || !color_strikes(face).is_empty()
}

/// Whether `glyph` of `face` draws in colour.
pub(crate) fn has_color(face: &Font, glyph: u16) -> bool {
    let id = GlyphId::new(u32::from(glyph));
    face.color_glyphs().get(id).is_some() || color_strikes(face).select_bitmap(id, None).is_some()
}

/// `glyph` of `face` drawn at `px` pixels per em; `None` when it has no
/// colour data, or the data is broken or too large.
fn render(face: &Font, glyph: u16, px: f32) -> Option<ColorImage> {
    let id = GlyphId::new(u32::from(glyph));
    match face.color_glyphs().get(id) {
        Some(colr) => paint::render(face, &colr, px),
        None => bitmap::render(face, id, px),
    }
}

/// The images one font drew, by glyph and size.
#[derive(Default)]
pub(crate) struct ColorCache {
    images: BTreeMap<(u16, u32), Option<Rc<ColorImage>>>,
    bytes: usize,
}

impl ColorCache {
    pub(crate) fn image(&mut self, face: &Font, glyph: u16, px: f32) -> Option<Rc<ColorImage>> {
        let key = (glyph, px.to_bits());
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        let image = render(face, glyph, px).map(Rc::new);
        let size = image.as_ref().map_or(0, |i| i.bgra.len()) + 64;
        if self.bytes + size > BUDGET {
            self.images.clear();
            self.bytes = 0;
        }
        self.bytes += size;
        self.images.insert(key, image.clone());
        image
    }
}

/// Composites `image` with its top-left at (`x`, `y`) into a BGRA buffer,
/// scaled by `opacity` (0–255), inside `clip` (`x0, y0, x1, y1`, already
/// within the buffer).
pub(crate) fn blit(
    pixels: &mut [u8],
    stride: usize,
    (x, y): (i32, i32),
    image: &ColorImage,
    opacity: u8,
    clip: (i32, i32, i32, i32),
) {
    let (w, h) = (image.width as i32, image.height as i32);
    let (x0, y0) = (x.max(clip.0), y.max(clip.1));
    let (x1, y1) = (
        x.saturating_add(w).min(clip.2),
        y.saturating_add(h).min(clip.3),
    );
    for sy in y0..y1 {
        let src_row = ((sy - y) * w) as usize * 4;
        let dst_row = sy as usize * stride;
        for sx in x0..x1 {
            let s = src_row + (sx - x) as usize * 4;
            let [b, g, r, a] = [
                image.bgra[s],
                image.bgra[s + 1],
                image.bgra[s + 2],
                image.bgra[s + 3],
            ];
            let alpha = (u32::from(a) * u32::from(opacity) + 127) / 255;
            if alpha == 0 {
                continue;
            }
            // Back to straight colour for the shared blend.
            let straight =
                |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
            let d = dst_row + sx as usize * 4;
            crate::font_atlas::blend_coverage(
                &mut pixels[d..d + 4],
                [straight(b), straight(g), straight(r), 255],
                alpha,
            );
        }
    }
}

/// Converts premultiplied RGBA floats (0–1) to premultiplied BGRA bytes.
fn to_bgra(rgba: &[[f32; 4]]) -> Vec<u8> {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    rgba.iter()
        .flat_map(|&[r, g, b, a]| [byte(b), byte(g), byte(r), byte(a)])
        .collect()
}

#[cfg(test)]
#[path = "color_tests.rs"]
mod tests;
