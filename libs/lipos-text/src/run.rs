// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! [`TextRun`]: a line of text as positioned glyphs, the form every backend
//! draws. Shaping is one glyph per NFC character with kerning and font
//! fallback; a run already carries what full shaping and bidi need (glyph
//! ids, a font per glyph, source clusters, a bidi level), so those can come
//! later without changing it.

use alloc::vec::Vec;

use crate::font_atlas::{blend_coverage, round_pixel};
use crate::fonts::{FontId, Fonts};
use crate::typography::{is_combining_mark, normalized_chars};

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
    /// Byte offset in the source text of the cluster the glyph draws;
    /// combining marks share their base character's cluster.
    pub cluster: u32,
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
    /// glyph.
    pub fn shape_spaced(&self, text: &str, font: FontId, px: f32, letter_spacing: f32) -> TextRun {
        let mut glyphs = Vec::with_capacity(text.len());
        let width = self.each_glyph(text, font, px, letter_spacing, |g| glyphs.push(g));
        TextRun {
            glyphs,
            px,
            width,
            ascent: self.ascent(font, px),
            line_height: self.line_height(font, px),
            level: 0,
        }
    }

    /// Calls `f` with each glyph of `text`; returns the pen advance.
    pub(crate) fn each_glyph(
        &self,
        text: &str,
        font: FontId,
        px: f32,
        spacing: f32,
        mut f: impl FnMut(ShapedGlyph),
    ) -> f32 {
        let mut pen = 0.0;
        let mut previous: Option<(FontId, u16)> = None;
        let mut start = 0;
        let ends = text
            .char_indices()
            .filter(|&(i, c)| i > 0 && !is_combining_mark(c))
            .map(|(i, _)| i)
            .chain(core::iter::once(text.len()));
        for end in ends {
            for c in normalized_chars(&text[start..end]) {
                let (gf, glyph) = self.resolve(c, font);
                if let Some((pf, pg)) = previous.filter(|&(pf, _)| pf == gf) {
                    pen += self.with(pf, |a| a.glyph_kerning(pg, glyph, px));
                }
                f(ShapedGlyph {
                    glyph,
                    font: gf,
                    x: pen,
                    y: 0.0,
                    cluster: start as u32,
                });
                pen += self.with(gf, |a| a.glyph_advance(glyph, px)) + spacing;
                previous = Some((gf, glyph));
            }
            start = end;
        }
        pen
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
