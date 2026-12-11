// SPDX-License-Identifier: MIT OR Apache-2.0
//! Filtered bitmap drawing.

extern crate alloc;
use alloc::vec::Vec;

use super::tests::{canvas_with, pixel, BG};
use super::{Bitmap, Canvas, Color};
use crate::layout::Rect;

#[test]
fn a_bitmap_at_its_own_size_is_copied_exactly() {
    let red = [0, 0, 255, 255];
    let half = [255, 0, 0, 128];
    let bitmap = Bitmap::from_bgra(2, 2, [red, half, half, red].concat()).unwrap();
    assert!(Bitmap::from_bgra(2, 2, alloc::vec![0; 3]).is_none());
    let pixels = canvas_with(|c| c.draw_bitmap(Rect::new(4.0, 4.0, 2.0, 2.0), &bitmap));
    assert_eq!(pixel(&pixels, 4, 4), Color::rgb(255, 0, 0));
    assert_eq!(pixel(&pixels, 5, 5), Color::rgb(255, 0, 0));
    let blended = pixel(&pixels, 5, 4);
    assert!(
        blended.b() > 100 && blended.b() < 140,
        "half alpha: {blended:?}"
    );
    assert_eq!(pixel(&pixels, 6, 4), BG, "nothing outside dest");
}

#[test]
fn an_enlarged_bitmap_is_interpolated() {
    let (red, blue) = ([0, 0, 255, 255], [255, 0, 0, 255]);
    let bitmap = Bitmap::from_bgra(2, 1, [red, blue].concat()).unwrap();
    let pixels = canvas_with(|c| c.draw_bitmap(Rect::new(0.0, 0.0, 16.0, 1.0), &bitmap));
    let row: Vec<Color> = (0..16).map(|x| pixel(&pixels, x, 0)).collect();
    assert_eq!(row[0], Color::rgb(255, 0, 0), "edges keep the edge pixel");
    assert_eq!(row[15], Color::rgb(0, 0, 255));
    assert!(
        row.windows(2).all(|p| p[0].r() >= p[1].r()),
        "red fades out"
    );
    let steps = row.windows(2).filter(|p| p[0] != p[1]).count();
    assert!(steps > 4, "a ramp, not two blocks: {row:?}");
}

#[test]
fn a_shrunk_bitmap_averages_the_pixels_it_covers() {
    let (black, white) = ([0, 0, 0, 255], [255, 255, 255, 255]);
    let checker: Vec<u8> = (0..64)
        .flat_map(|i| {
            if (i % 8 + i / 8) % 2 == 0 {
                black
            } else {
                white
            }
        })
        .collect();
    let bitmap = Bitmap::from_bgra(8, 8, checker).unwrap();
    let pixels = canvas_with(|c| c.draw_bitmap(Rect::new(0.0, 0.0, 2.0, 2.0), &bitmap));
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let grey = pixel(&pixels, x, y);
        assert!(grey.r().abs_diff(128) <= 1, "({x}, {y}): {grey:?}");
    }
}

#[test]
fn transparent_pixels_do_not_darken_an_enlarged_edge() {
    let bitmap = Bitmap::from_bgra(2, 1, [[255, 255, 255, 255], [0, 0, 0, 0]].concat()).unwrap();
    let px = super::resample::sample(&bitmap, 8, 1, 4, 0);
    assert_eq!(&px[..3], &[255, 255, 255], "color stays white");
    assert!(px[3] > 0 && px[3] < 255, "only alpha fades: {px:?}");
}
