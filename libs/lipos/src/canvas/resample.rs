// SPDX-License-Identifier: MIT OR Apache-2.0
//! Filtered bitmap sampling for [`draw_bitmap`](super::Canvas::draw_bitmap).
//!
//! Each axis is filtered on its own: enlarging interpolates the two nearest
//! source pixels (bilinear), shrinking averages up to four samples spread over
//! the source pixels a destination pixel covers. Colors are weighted by their
//! alpha (premultiplied), so transparent pixels do not darken edges. At 1:1 a
//! destination pixel is exactly its source pixel.

use super::Bitmap;

/// Most samples per axis when shrinking.
const MAX_TAPS: usize = 4;

/// Up to [`MAX_TAPS`] `(source index, weight)` pairs; weights sum to 256.
struct Taps {
    taps: [(usize, u32); MAX_TAPS],
    len: usize,
}

impl Taps {
    /// Taps for destination index `d` of `dst`, reading a source `src` long.
    fn new(d: u64, src: u64, dst: u64) -> Self {
        let last = (src - 1) as usize;
        let mut taps = [(0, 0); MAX_TAPS];
        if src <= dst {
            // Center of `d` in source coordinates, in 1/256 px, minus half a pixel.
            let u = ((2 * d + 1) * src * 256 / (2 * dst)).saturating_sub(128);
            let (i, f) = ((u >> 8) as usize, (u & 255) as u32);
            taps[0] = (i.min(last), 256 - f);
            taps[1] = ((i + 1).min(last), f);
            return Self { taps, len: 2 };
        }
        let n = (src.div_ceil(dst) as usize).min(MAX_TAPS);
        let share = 256 / n as u32;
        for (k, tap) in taps.iter_mut().enumerate().take(n) {
            let at = (d * src * 2 * n as u64 + (2 * k as u64 + 1) * src) / (2 * n as u64 * dst);
            *tap = ((at as usize).min(last), share);
        }
        taps[0].1 += 256 - share * n as u32;
        Self { taps, len: n }
    }

    fn iter(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.taps[..self.len].iter().copied()
    }
}

/// The straight-alpha BGRA color of `bitmap` drawn `w` × `h` pixels large, at
/// destination pixel (`dx`, `dy`) counted from the top-left of the drawing.
pub(super) fn sample(bitmap: &Bitmap, w: u64, h: u64, dx: u64, dy: u64) -> [u8; 4] {
    let (bw, bh) = (u64::from(bitmap.width()), u64::from(bitmap.height()));
    let src = bitmap.pixels();
    let (cols, rows) = (Taps::new(dx, bw, w), Taps::new(dy, bh, h));
    let (mut acc, mut alpha) = ([0u64; 3], 0u64);
    for (sy, wy) in rows.iter() {
        for (sx, wx) in cols.iter() {
            let at = (sy * bw as usize + sx) * 4;
            let weight = u64::from(wx * wy) * u64::from(src[at + 3]);
            for (ch, sum) in acc.iter_mut().enumerate() {
                *sum += u64::from(src[at + ch]) * weight;
            }
            alpha += weight;
        }
    }
    if alpha == 0 {
        return [0; 4];
    }
    let channel = |sum: u64| ((sum + alpha / 2) / alpha) as u8;
    let a = (alpha + (1 << 15)) >> 16;
    [channel(acc[0]), channel(acc[1]), channel(acc[2]), a as u8]
}
