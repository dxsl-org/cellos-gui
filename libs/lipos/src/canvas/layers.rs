// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pixel snapshots behind the CPU canvas's opacity groups and rounded clips.

extern crate alloc;
use alloc::vec::Vec;

use lipos_raster::RoundRect;

/// A pushed opacity group: its alpha and, below 1, the pixels it may change.
pub(super) struct Layer {
    pub alpha: f32,
    pub snapshot: Option<Snapshot>,
}

/// A copy of the pixels of a rectangle (`x0..x1`, `y0..y1`).
pub(super) struct Snapshot {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    pixels: Vec<u8>,
}

impl Snapshot {
    /// Copy the rectangle out of a buffer with `stride` bytes per row; the
    /// rectangle must lie inside the buffer (the canvas clip guarantees it).
    pub fn take(buf: &[u8], stride: usize, x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let (x1, y1) = (x1.max(x0), y1.max(y0));
        let row = (x1 - x0) as usize * 4;
        let mut pixels = Vec::with_capacity(row * (y1 - y0) as usize);
        for y in y0..y1 {
            let at = y as usize * stride + x0 as usize * 4;
            pixels.extend_from_slice(&buf[at..at + row]);
        }
        Self {
            x0,
            y0,
            x1,
            y1,
            pixels,
        }
    }

    fn rows(&self) -> impl Iterator<Item = (i32, &[u8])> {
        let row = (self.x1 - self.x0) as usize * 4;
        (self.y0..self.y1).zip(self.pixels.chunks_exact(row.max(1)))
    }

    /// Put back the saved pixels outside `shape`, in proportion to how much of
    /// each pixel lies outside it: what was drawn there since the snapshot is
    /// clipped away, with anti-aliased rounded edges.
    pub fn restore_outside(&self, buf: &mut [u8], stride: usize, shape: &RoundRect) {
        for (y, saved) in self.rows() {
            for x in self.x0..self.x1 {
                let (col, row) = (x - shape.x, y - shape.y);
                let cov = if col >= 0 && row >= 0 {
                    shape.coverage(col as u32, row as u32)
                } else {
                    0
                };
                if cov == lipos_raster::OPAQUE {
                    continue;
                }
                let from = (x - self.x0) as usize * 4;
                let to = y as usize * stride + x as usize * 4;
                let (now, was) = (&mut buf[to..to + 4], &saved[from..from + 4]);
                for (n, &s) in now.iter_mut().zip(was) {
                    let (n32, s32) = (i32::from(*n), i32::from(s));
                    *n = (s32 + (((n32 - s32) * cov as i32 + 128) >> 8)) as u8;
                }
            }
        }
    }

    /// Blend the buffer back towards the saved pixels: `saved + (now - saved)
    /// × alpha`, which is what drawing at `alpha` into a separate layer and
    /// compositing it gives for src-over painting.
    pub fn blend_back(&self, buf: &mut [u8], stride: usize, alpha: f32) {
        let a = (alpha * 256.0) as i32;
        for (y, saved) in self.rows() {
            let at = y as usize * stride + self.x0 as usize * 4;
            let now = &mut buf[at..at + saved.len()];
            for (n, &s) in now.iter_mut().zip(saved) {
                let (n32, s32) = (i32::from(*n), i32::from(s));
                *n = (s32 + (((n32 - s32) * a + 128) >> 8)) as u8;
            }
        }
    }
}

/// The boxes of `shape`'s rounded corners inside `clip` (`x0, y0, x1, y1`):
/// the only pixels a rounded clip has to restore.
pub(super) fn corner_boxes(
    shape: &RoundRect,
    clip: (i32, i32, i32, i32),
) -> Vec<(i32, i32, i32, i32)> {
    let r = shape.radii;
    let (x, y) = (shape.x, shape.y);
    let (right, bottom) = (x + shape.w as i32, y + shape.h as i32);
    let limit = |v: u32| v.min(shape.w / 2).min(shape.h / 2) as i32;
    let (tl, tr, br, bl) = (
        limit(r.top_left),
        limit(r.top_right),
        limit(r.bottom_right),
        limit(r.bottom_left),
    );
    [
        (x, y, x + tl, y + tl),
        (right - tr, y, right, y + tr),
        (right - br, bottom - br, right, bottom),
        (x, bottom - bl, x + bl, bottom),
    ]
    .into_iter()
    .map(|(x0, y0, x1, y1)| {
        (
            x0.max(clip.0),
            y0.max(clip.1),
            x1.min(clip.2),
            y1.min(clip.3),
        )
    })
    .filter(|&(x0, y0, x1, y1)| x0 < x1 && y0 < y1)
    .collect()
}
