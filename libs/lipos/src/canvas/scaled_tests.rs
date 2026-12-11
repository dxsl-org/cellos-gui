// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::vec::Vec;

use super::ScaledCanvas;
use crate::canvas::{Canvas, Color, FramebufferCanvas, Paint, Radii};
use crate::layout::{Point, Rect};
use crate::text::{FontId, Fonts};

const W: u32 = 40;
const H: u32 = 30;
const INK: Color = Color::rgb(200, 100, 50);

fn draw(scale: f32, f: impl FnOnce(&mut ScaledCanvas<'_>)) -> Vec<u8> {
    let mut pixels = alloc::vec![0u8; (W * H * 4) as usize];
    let mut fb = FramebufferCanvas::new(&mut pixels, W * 4, W, H);
    fb.fill_rect(Rect::new(0.0, 0.0, W as f32, H as f32), Color::WHITE);
    f(&mut ScaledCanvas::new(&mut fb, scale));
    pixels
}

fn at(pixels: &[u8], x: u32, y: u32) -> Color {
    let o = ((y * W + x) * 4) as usize;
    Color(u32::from_le_bytes([
        pixels[o],
        pixels[o + 1],
        pixels[o + 2],
        pixels[o + 3],
    ]))
}

/// Rows `y` whose pixel at column `x` is `INK`.
fn inked_rows(pixels: &[u8], x: u32) -> Vec<u32> {
    (0..H).filter(|&y| at(pixels, x, y) == INK).collect()
}

#[test]
fn a_one_pixel_border_stays_opaque_at_fractional_scales() {
    for scale in [1.25f32, 1.5] {
        let px = draw(scale, |c| {
            c.stroke_round_rect(
                Rect::new(2.0, 2.0, 16.0, 12.0),
                Radii::ZERO,
                1.0,
                &Paint::from(INK),
            );
        });
        // The top edge is whole rows of the ink color, none blended.
        let rows = inked_rows(&px, 10);
        assert!(!rows.is_empty(), "scale {scale}: no border drawn");
        for y in 0..H {
            let c = at(&px, 10, y);
            assert!(
                c == INK || c == Color::WHITE,
                "scale {scale}: blended pixel {c:?} at row {y}"
            );
        }
    }
}

#[test]
fn geometry_and_size_scale_by_the_factor() {
    let px = draw(2.0, |c| {
        assert_eq!((c.width(), c.height()), (W / 2, H / 2), "logical size");
        c.fill_rect(Rect::new(1.0, 2.0, 3.0, 4.0), INK);
    });
    assert_eq!(inked_rows(&px, 3), (4..12).collect::<Vec<_>>());
    assert_eq!(at(&px, 1, 5), Color::WHITE);
    assert_eq!(at(&px, 2, 5), INK);
    assert_eq!(at(&px, 7, 5), INK);
    assert_eq!(at(&px, 8, 5), Color::WHITE);
}

#[test]
fn a_clip_reads_back_in_logical_pixels() {
    let _ = draw(2.0, |c| {
        c.push_clip(Rect::new(1.0, 1.0, 5.0, 4.0), Radii::ZERO);
        assert_eq!(c.clip_rect(), Some(Rect::new(1.0, 1.0, 5.0, 4.0)));
        c.pop_clip();
    });
}

#[test]
fn a_line_keeps_its_logical_weight() {
    let px = draw(2.0, |c| {
        c.draw_line(Point::new(1.0, 5.0), Point::new(15.0, 5.0), INK)
    });
    assert_eq!(inked_rows(&px, 10), [10, 11]);
}

#[test]
fn a_scaled_run_matches_shaping_at_the_scaled_size() {
    let fonts = Fonts::new();
    let run = fonts.shape("Lipos Việt", FontId::UI, 16.0);
    let scaled = super::scaled_run(&run, 1.5);
    let direct = fonts.shape("Lipos Việt", FontId::UI, 24.0);
    assert_eq!(scaled.glyphs.len(), direct.glyphs.len());
    for (a, b) in scaled.glyphs.iter().zip(&direct.glyphs) {
        assert_eq!(a.glyph, b.glyph);
        assert!((a.x - b.x).abs() < 0.5, "glyph at {} vs {}", a.x, b.x);
    }
    assert!((scaled.width - direct.width).abs() < 0.5);
}
