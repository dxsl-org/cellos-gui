// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where two frames differ, for a failing frame comparison to point at.

use crate::target::PixelRect;

/// The bounding box of the pixels that differ between two frames of the same
/// `width` (BGRA bytes, row after row, as [`Harness::frame`](super::Harness::frame)
/// returns them), and how many pixels differ; `None` when they are equal.
///
/// # Panics
///
/// When the frames differ in length, or are not whole rows of `width` pixels.
pub fn diff(a: &[u8], b: &[u8], width: u32) -> Option<(PixelRect, usize)> {
    assert_eq!(a.len(), b.len(), "frames differ in size");
    let row = width as usize * 4;
    assert!(
        row > 0 && a.len().is_multiple_of(row),
        "frames are not rows of {width} pixels"
    );
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    let mut count = 0;
    let (pixels_a, pixels_b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    for (i, (pa, pb)) in pixels_a.iter().zip(pixels_b).enumerate() {
        if pa != pb {
            let (x, y) = (i % width as usize, i / width as usize);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            count += 1;
        }
    }
    (count > 0).then(|| {
        let rect = PixelRect {
            x: x0 as i32,
            y: y0 as i32,
            w: (x1 - x0 + 1) as u32,
            h: (y1 - y0 + 1) as u32,
        };
        (rect, count)
    })
}
