// SPDX-License-Identifier: MIT OR Apache-2.0
//! Offscreen layers of the CPU canvas: a subtree drawn rotated or skewed.
//!
//! The raster draws onto opaque pixels only, so a layer is drawn twice, on
//! black and on white: for src-over painting the two differ by exactly
//! `255 × (1 − alpha)`, which gives each pixel's coverage, and the black
//! copy is its colour premultiplied by it. The layer is then mapped onto
//! the canvas through the inverse transform, sampled bilinearly (so its
//! edges come out anti-aliased).

extern crate alloc;
use alloc::vec::Vec;

use crate::layout::{Point, Rect};
use crate::math::Affine;

/// Most pixels a layer buffer may hold (its resolution drops past it).
const MAX_PIXELS: f32 = 4096.0 * 4096.0;

/// A layer's pixels: premultiplied BGRA, `width × height`, covering
/// `bounds` (layer coordinates) at `scale` pixels per unit.
pub(super) struct LayerPixels {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub bounds: Rect,
}

/// Planned offscreen buffer layout for a rotated or skewed [`paint_layer`](super::Canvas::paint_layer).
#[derive(Clone, Copy, Debug)]
pub struct OffscreenPlan {
    /// Target surface clip bounds `(x0, y0, x1, y1)` covered by the layer.
    pub clip_ints: (i32, i32, i32, i32),
    /// Visible layer-coordinate bounds rounded out to whole units.
    pub bounds: Rect,
    /// Offscreen buffer width in pixels.
    pub width: u32,
    /// Offscreen buffer height in pixels.
    pub height: u32,
    /// Resolution scale (offscreen pixels per layer unit).
    pub scale: f32,
    /// Inverse transform mapping target pixels back to layer coordinates.
    pub to_layer: Affine,
}

/// Compute the clipped offscreen buffer layout for `bounds` drawn through
/// `transform` inside `(clip_rect, clip_ints)`; `None` when nothing is visible.
pub fn plan_offscreen_layer(
    bounds: Rect,
    transform: Affine,
    clip_rect: Rect,
    clip_ints: (i32, i32, i32, i32),
) -> Option<OffscreenPlan> {
    let to_layer = transform.invert()?;
    let area = transform.map_rect(bounds).intersect(&clip_rect)?;
    let ints = (
        (libm::floorf(area.x) as i32).max(clip_ints.0),
        (libm::floorf(area.y) as i32).max(clip_ints.1),
        (libm::ceilf(area.x + area.w) as i32).min(clip_ints.2),
        (libm::ceilf(area.y + area.h) as i32).min(clip_ints.3),
    );
    if ints.0 >= ints.2 || ints.1 >= ints.3 {
        return None;
    }
    let seen = Rect::new(
        ints.0 as f32,
        ints.1 as f32,
        (ints.2 - ints.0) as f32,
        (ints.3 - ints.1) as f32,
    );
    let seen = to_layer.map_rect(seen).intersect(&bounds)?;
    let (x0, y0) = (libm::floorf(seen.x), libm::floorf(seen.y));
    let bounds = Rect::new(
        x0,
        y0,
        libm::ceilf(seen.x + seen.w) - x0,
        libm::ceilf(seen.y + seen.h) - y0,
    );
    let (width, height, scale) = layout(bounds, transform)?;
    Some(OffscreenPlan {
        clip_ints: ints,
        bounds,
        width,
        height,
        scale,
        to_layer,
    })
}

/// The buffer size and resolution for `bounds` drawn through `t`; `None`
/// when there is nothing to draw.
pub(super) fn layout(bounds: Rect, t: Affine) -> Option<(u32, u32, f32)> {
    let mut scale = t.max_scale().clamp(1.0 / 16.0, 8.0);
    let area = bounds.w * bounds.h * scale * scale;
    if area > MAX_PIXELS {
        scale *= libm::sqrtf(MAX_PIXELS / area);
    }
    let (w, h) = (libm::ceilf(bounds.w * scale), libm::ceilf(bounds.h * scale));
    (w >= 1.0 && h >= 1.0 && w.is_finite() && h.is_finite()).then_some((w as u32, h as u32, scale))
}

/// An opaque buffer of `n` pixels, black or white.
pub(super) fn backdrop(n: usize, white: bool) -> Vec<u8> {
    let v = if white { 255 } else { 0 };
    let mut px = alloc::vec![v; n * 4];
    px.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|p| p[3] = 255);
    px
}

/// Coverage from the two renderings, into `black`'s alpha (its colours are
/// already premultiplied by it).
pub(super) fn coverage(black: &mut [u8], white: &[u8]) {
    let pairs = black
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(white.as_chunks::<4>().0);
    for (b, w) in pairs {
        let gap: u32 = (0..3).map(|c| u32::from(w[c].saturating_sub(b[c]))).sum();
        let alpha = 255 - (gap + 1) / 3;
        b[3] = alpha as u8;
        for c in &mut b[..3] {
            *c = (*c).min(alpha as u8);
        }
    }
}

/// Draw `layer` onto `dst` (opaque BGRA rows of `stride` bytes) inside
/// `clip` (`x0, y0, x1, y1` in pixels), mapped by `to_layer` (canvas →
/// layer coordinates), faded by `opacity`.
pub(super) fn composite(
    dst: &mut [u8],
    stride: usize,
    clip: (i32, i32, i32, i32),
    layer: &LayerPixels,
    to_layer: Affine,
    opacity: f32,
) {
    let fade = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
    let (w, h) = (layer.width as i64, layer.height as i64);
    let texel = |x: i64, y: i64| -> [u32; 4] {
        if x < 0 || y < 0 || x >= w || y >= h {
            return [0; 4];
        }
        let at = ((y * w + x) * 4) as usize;
        let p = &layer.pixels[at..at + 4];
        [p[0].into(), p[1].into(), p[2].into(), p[3].into()]
    };
    for y in clip.1..clip.3 {
        for x in clip.0..clip.2 {
            let p = to_layer.map_point(Point::new(x as f32 + 0.5, y as f32 + 0.5));
            let u = (p.x - layer.bounds.x) * layer.scale - 0.5;
            let v = (p.y - layer.bounds.y) * layer.scale - 0.5;
            if !(u > -1.0 && v > -1.0 && u < w as f32 && v < h as f32) {
                continue;
            }
            let (x0, y0) = (libm::floorf(u) as i64, libm::floorf(v) as i64);
            let fx = ((u - x0 as f32) * 256.0) as u32;
            let fy = ((v - y0 as f32) * 256.0) as u32;
            let (a, b, c, d) = (
                texel(x0, y0),
                texel(x0 + 1, y0),
                texel(x0, y0 + 1),
                texel(x0 + 1, y0 + 1),
            );
            let mut px = [0u32; 4];
            for ch in 0..4 {
                let top = a[ch] * (256 - fx) + b[ch] * fx;
                let bottom = c[ch] * (256 - fx) + d[ch] * fx;
                // ×256×256 from the weights, ×256 from the fade.
                px[ch] = (((top * (256 - fy) + bottom * fy) >> 16) * fade) >> 8;
            }
            if px[3] == 0 {
                continue;
            }
            let at = y as usize * stride + x as usize * 4;
            let out = &mut dst[at..at + 4];
            let keep = 255 - px[3].min(255);
            for ch in 0..3 {
                out[ch] = (px[ch] + (u32::from(out[ch]) * keep + 127) / 255).min(255) as u8;
            }
            out[3] = 255;
        }
    }
}
