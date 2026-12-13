// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Embedded bitmap glyphs (`CBDT`, `sbix`): the strike nearest the size is
//! decoded (PNG or raw BGRA) and scaled to the size by area averaging.

use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::model::glyph::bitmap::{Origin, Pixels};
use read_fonts::types::GlyphId;
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;

use super::{ColorImage, MAX_SIDE};

pub(super) fn render(face: &Font, glyph: GlyphId, px: f32) -> Option<ColorImage> {
    if px <= 0.0 {
        return None;
    }
    let bitmap = super::color_strikes(face).select_bitmap(glyph, Some(px))?;
    let (w, h, bgra) = match bitmap.pixels() {
        Pixels::Png(data) => decode_png(data)?,
        Pixels::Bgra(raw) => (raw.width(), raw.height(), raw.data().to_vec()),
        Pixels::Mask(_) => return None,
    };
    let fits = |v: u32| v > 0 && v <= MAX_SIDE;
    if !fits(w) || !fits(h) || bgra.len() != (w * h * 4) as usize {
        return None;
    }
    // Strike pixels: the image's top-left from the glyph origin, y up.
    let ppem = f32::from(bitmap.ppem().max(1));
    let units = f32::from(face.units_per_em().max(1));
    let outer = |v: i32| v as f32 * ppem / units;
    let left = outer(bitmap.x_bearing()) + bitmap.inner_x_bearing() as f32;
    let top = outer(bitmap.y_bearing())
        + match bitmap.origin() {
            Origin::TopLeft => bitmap.inner_y_bearing(),
            Origin::BottomLeft => bitmap.inner_y_bearing() + h as i32,
        } as f32;
    // One scale for size and placement, small enough for the side limit.
    let scale = (px / ppem).min(MAX_SIDE as f32 / w.max(h) as f32);
    let (dw, dh) = (scaled(w, scale), scaled(h, scale));
    Some(ColorImage {
        left: libm::roundf(left * scale) as i32,
        top: libm::roundf(-top * scale) as i32,
        width: dw,
        height: dh,
        bgra: resample(&bgra, (w, h), (dw, dh)),
    })
}

fn scaled(side: u32, scale: f32) -> u32 {
    (libm::ceilf(side as f32 * scale) as u32).clamp(1, MAX_SIDE)
}

/// A PNG as premultiplied BGRA.
fn decode_png(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let options = DecoderOptions::new_safe()
        .set_max_width(MAX_SIDE as usize)
        .set_max_height(MAX_SIDE as usize)
        .png_set_strip_to_8bit(true);
    let mut decoder = zune_png::PngDecoder::new_with_options(ZCursor::new(data), options);
    decoder.decode_headers().ok()?;
    let (w, h) = decoder.dimensions()?;
    let space = decoder.colorspace()?;
    let pixels = decoder.decode_raw().ok()?;
    let channels = match space {
        ColorSpace::RGBA => 4,
        ColorSpace::RGB => 3,
        ColorSpace::LumaA => 2,
        ColorSpace::Luma => 1,
        _ => return None,
    };
    if pixels.len() != w * h * channels {
        return None;
    }
    let premultiply = |c: u8, a: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
    let bgra = pixels
        .chunks_exact(channels)
        .flat_map(|p| {
            let (r, g, b, a) = match channels {
                4 => (p[0], p[1], p[2], p[3]),
                3 => (p[0], p[1], p[2], 255),
                2 => (p[0], p[0], p[0], p[1]),
                _ => (p[0], p[0], p[0], 255),
            };
            [premultiply(b, a), premultiply(g, a), premultiply(r, a), a]
        })
        .collect();
    Some((w as u32, h as u32, bgra))
}

/// Premultiplied BGRA scaled from `src` to `dst` size: each output pixel
/// averages the source area it covers (a box filter).
fn resample(pixels: &[u8], (sw, sh): (u32, u32), (dw, dh): (u32, u32)) -> Vec<u8> {
    if (sw, sh) == (dw, dh) {
        return pixels.to_vec();
    }
    let (fx, fy) = (sw as f32 / dw as f32, sh as f32 / dh as f32);
    let mut out = Vec::with_capacity((dw * dh * 4) as usize);
    for y in 0..dh {
        let (y0, y1) = (y as f32 * fy, (y as f32 + 1.0) * fy);
        for x in 0..dw {
            let (x0, x1) = (x as f32 * fx, (x as f32 + 1.0) * fx);
            let mut sum = [0.0f32; 4];
            let mut area = 0.0;
            let mut sy = libm::floorf(y0) as u32;
            while (sy as f32) < y1 && sy < sh {
                let cover_y = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                let mut sx = libm::floorf(x0) as u32;
                while (sx as f32) < x1 && sx < sw {
                    let cover = cover_y * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                    let i = ((sy * sw + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += f32::from(pixels[i + c]) * cover;
                    }
                    area += cover;
                    sx += 1;
                }
                sy += 1;
            }
            let area = area.max(f32::EPSILON);
            out.extend(sum.map(|s| libm::roundf(s / area).clamp(0.0, 255.0) as u8));
        }
    }
    out
}
