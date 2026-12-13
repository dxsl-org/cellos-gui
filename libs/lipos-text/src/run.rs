// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! [`TextRun`]: a line of text as positioned glyphs, the form every backend
//! draws. Text is shaped with OpenType rules and font fallback (see
//! `shape.rs`), left to right; a run already carries what bidi needs (a
//! bidi level), so it can come later without changing it.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use crate::cache::{key, MAX_CACHED_TEXT};
use crate::font_atlas::{blend_coverage, round_pixel};
use crate::fonts::{FontId, Fonts};

/// One positioned glyph of a [`TextRun`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id in `font`.
    pub glyph: u16,
    /// The font the glyph comes from (a fallback font for a character the
    /// requested font lacks).
    pub font: FontId,
    /// Pen position from the run's start, in pixels.
    pub x: f32,
    /// Offset from the baseline, in pixels (down is positive).
    pub y: f32,
    /// Byte offset in the source text of the cluster the glyph draws: glyphs
    /// of one grapheme (a letter with its marks, an emoji sequence) share it,
    /// and a ligature has the cluster of its first character.
    pub cluster: u32,
    /// Drawn in the font's own colours (an emoji), not the text colour;
    /// only with the `color-glyphs` feature.
    pub color: bool,
}

/// A shaped line: glyphs with positions, at one size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextRun {
    /// The glyphs in visual order.
    pub glyphs: Vec<ShapedGlyph>,
    /// Size in pixels per em.
    pub px: f32,
    /// Advance width of the whole run.
    pub width: f32,
    /// Line top to baseline.
    pub ascent: f32,
    /// Line box height.
    pub line_height: f32,
    /// Bidi embedding level (0: left to right; only 0 is produced today).
    pub level: u8,
}

impl TextRun {
    /// Pen position of each cluster boundary: `(byte offset, x)` from `0`
    /// through the text's length, for carets and hit testing.
    pub fn boundaries(&self, text_len: usize, out: &mut Vec<(usize, f32)>) {
        out.clear();
        out.push((0, 0.0));
        for g in &self.glyphs {
            let at = g.cluster as usize;
            if at > 0 && out.last().is_some_and(|&(b, _)| b < at) {
                out.push((at, g.x));
            }
        }
        if text_len > 0 {
            out.push((text_len, self.width));
        }
    }
}

impl Fonts {
    /// Shape one line of `text` in `font` at `px` pixels.
    pub fn shape(&self, text: &str, font: FontId, px: f32) -> TextRun {
        self.shape_spaced(text, font, px, 0.0)
    }

    /// [`shape`](Self::shape) with `letter_spacing` pixels added after every
    /// cluster.
    pub fn shape_spaced(&self, text: &str, font: FontId, px: f32, letter_spacing: f32) -> TextRun {
        TextRun::clone(&self.shape_cached(text, font, px, letter_spacing))
    }

    /// [`shape_spaced`](Self::shape_spaced) without copying: the run is shared
    /// with a bounded cache, so text drawn every frame is shaped once.
    pub fn shape_cached(
        &self,
        text: &str,
        font: FontId,
        px: f32,
        letter_spacing: f32,
    ) -> Rc<TextRun> {
        if text.len() > MAX_CACHED_TEXT {
            return Rc::new(self.shape_uncached(text, font, px, letter_spacing));
        }
        let key = key(text, font, px, letter_spacing);
        if let Some(run) = self.runs.borrow_mut().get(&key, text) {
            return run;
        }
        let run = Rc::new(self.shape_uncached(text, font, px, letter_spacing));
        self.runs
            .borrow_mut()
            .insert(key, String::from(text), Rc::clone(&run));
        run
    }

    fn shape_uncached(&self, text: &str, font: FontId, px: f32, spacing: f32) -> TextRun {
        let mut glyphs = Vec::new();
        let width = self.shape_into(text, font, px, spacing, &mut glyphs);
        TextRun {
            glyphs,
            px,
            width,
            ascent: self.ascent(font, px),
            line_height: self.line_height(font, px),
            level: 0,
        }
    }

    /// Paint `run` with its line top-left at `(x, y)` into a BGRA buffer of
    /// `width` × `height` pixels and `stride` bytes per row, blending `color`
    /// (`[b, g, r, a]`) over it inside `clip` (`x0, y0, x1, y1`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_run(
        &self,
        pixels: &mut [u8],
        (width, height, stride): (u32, u32, usize),
        (x, y): (f32, f32),
        run: &TextRun,
        color: [u8; 4],
        clip: (i32, i32, i32, i32),
    ) {
        if stride == 0 || color[3] == 0 {
            return;
        }
        let surface_w = (width as usize).min(stride / 4).min(i32::MAX as usize) as i32;
        let surface_h = (height as usize)
            .min(pixels.len() / stride)
            .min(i32::MAX as usize) as i32;
        let clip = (
            clip.0.max(0),
            clip.1.max(0),
            clip.2.min(surface_w),
            clip.3.min(surface_h),
        );
        if clip.0 >= clip.2 || clip.1 >= clip.3 {
            return;
        }
        let baseline = y + run.ascent;
        for g in &run.glyphs {
            #[cfg(feature = "color-glyphs")]
            if g.color {
                if let Some(image) = self.color_image(g.font, g.glyph, run.px) {
                    let at = (
                        round_pixel(x + g.x) + image.left,
                        round_pixel(baseline + g.y) + image.top,
                    );
                    crate::color::blit(pixels, stride, at, &image, color[3], clip);
                    continue;
                }
            }
            self.with(g.font, |atlas| {
                let (metrics, bitmap) = atlas.rasterize_glyph(g.glyph, run.px);
                let gx = round_pixel(x + g.x + metrics.xmin as f32);
                let gy =
                    round_pixel(baseline + g.y - (metrics.ymin as f32 + metrics.height as f32));
                let x0 = gx.max(clip.0);
                let y0 = gy.max(clip.1);
                let x1 = gx
                    .saturating_add(metrics.width.min(i32::MAX as usize) as i32)
                    .min(clip.2);
                let y1 = gy
                    .saturating_add(metrics.height.min(i32::MAX as usize) as i32)
                    .min(clip.3);
                for screen_y in y0..y1 {
                    let source_row = (screen_y - gy) as usize * metrics.width;
                    let destination_row = screen_y as usize * stride;
                    for screen_x in x0..x1 {
                        let coverage = bitmap[source_row + (screen_x - gx) as usize];
                        let alpha = (color[3] as u32 * coverage as u32 + 127) / 255;
                        if alpha == 0 {
                            continue;
                        }
                        let offset = destination_row + screen_x as usize * 4;
                        blend_coverage(&mut pixels[offset..offset + 4], color, alpha);
                    }
                }
            });
        }
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
