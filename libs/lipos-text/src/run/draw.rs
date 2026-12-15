// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Painting a [`TextRun`] into a BGRA buffer.

use super::TextRun;
use crate::font_atlas::{blend_coverage, round_pixel};
use crate::fonts::Fonts;

impl Fonts {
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
