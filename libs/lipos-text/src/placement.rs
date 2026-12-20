// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Shared glyph placement for CPU and GPU text renderers.

#[cfg(feature = "color-glyphs")]
use alloc::rc::Rc;

#[cfg(feature = "color-glyphs")]
pub use crate::color::ColorImage;
use crate::font_atlas::{round_pixel, usable_px};
use crate::fonts::{FontId, Fonts};
use crate::run::TextRun;

/// One monochrome coverage glyph placed in pixel coordinates.
pub struct PlacedMask<'a> {
    /// Canonical resolved font id (atlas key).
    pub font: FontId,
    /// Glyph index within `font`.
    pub glyph: u16,
    /// Normalized `usable_px(run.px).to_bits()` (atlas key).
    pub px_bits: u32,
    /// Left pixel coordinate on the target surface.
    pub x: i32,
    /// Top pixel coordinate on the target surface.
    pub y: i32,
    /// Width of `bitmap` in pixels.
    pub width: u32,
    /// Height of `bitmap` in pixels.
    pub height: u32,
    /// Row-major R8 coverage bytes (`width * height`).
    pub bitmap: &'a [u8],
}

/// One premultiplied BGRA colour glyph placed in pixel coordinates.
#[cfg(feature = "color-glyphs")]
pub struct PlacedColor {
    /// Canonical resolved font id (atlas key).
    pub font: FontId,
    /// Glyph index within `font`.
    pub glyph: u16,
    /// Normalized `usable_px(run.px).to_bits()` (atlas key).
    pub px_bits: u32,
    /// Left pixel coordinate on the target surface.
    pub x: i32,
    /// Top pixel coordinate on the target surface.
    pub y: i32,
    /// Premultiplied BGRA glyph image.
    pub image: Rc<ColorImage>,
}

/// One placed glyph yielded by [`Fonts::place_run`].
pub enum PlacedGlyph<'a> {
    /// Monochrome alpha-mask glyph.
    Mask(PlacedMask<'a>),
    /// Full-colour glyph (emoji).
    #[cfg(feature = "color-glyphs")]
    Color(PlacedColor),
}

impl Fonts {
    /// Compute pixel placement for every glyph in `run` positioned at `(x, y)`
    /// and invoke `emit` in draw order.
    ///
    /// # Panics
    ///
    /// While emitting monochrome glyphs, `Fonts` holds an internal `RefCell`
    /// borrow on the resolved face's glyph atlas; `emit` must not re-enter
    /// methods on the same `Fonts` instance.
    pub fn place_run(
        &self,
        (x, y): (f32, f32),
        run: &TextRun,
        mut emit: impl FnMut(PlacedGlyph<'_>),
    ) {
        let baseline = y + run.ascent;
        let px_bits = usable_px(run.px).to_bits();
        for g in &run.glyphs {
            let font = self.resolved_font(g.font);
            #[cfg(feature = "color-glyphs")]
            if g.color {
                if let Some(image) = self.color_glyph(font, g.glyph, run.px) {
                    let gx = round_pixel(x + g.x).saturating_add(image.left);
                    let gy = round_pixel(baseline + g.y).saturating_add(image.top);
                    emit(PlacedGlyph::Color(PlacedColor {
                        font,
                        glyph: g.glyph,
                        px_bits,
                        x: gx,
                        y: gy,
                        image,
                    }));
                    continue;
                }
            }
            self.glyph_mask(font, g.glyph, run.px, |metrics, bitmap| {
                let gx = round_pixel(x + g.x + metrics.xmin as f32);
                let gy =
                    round_pixel(baseline + g.y - (metrics.ymin as f32 + metrics.height as f32));
                emit(PlacedGlyph::Mask(PlacedMask {
                    font,
                    glyph: g.glyph,
                    px_bits,
                    x: gx,
                    y: gy,
                    width: metrics.width as u32,
                    height: metrics.height as u32,
                    bitmap,
                }));
            });
        }
    }
}
