// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::vec::Vec;

use super::{Canvas, Color, FramebufferCanvas, Paint, Radii};
use crate::layout::{Point, Rect};

/// Whether `c` lies strictly between [`BG`] and [`INK`] in every channel.
fn between(c: Color) -> bool {
    [(c.r(), 1, 200), (c.g(), 2, 100), (c.b(), 3, 50)]
        .iter()
        .all(|&(v, a, b)| v > a.min(b) && v < a.max(b))
}

const W: u32 = 32;
const H: u32 = 24;
pub(super) const BG: Color = Color::rgb(1, 2, 3);
const INK: Color = Color::rgb(200, 100, 50);

pub(super) fn pixel(pixels: &[u8], x: u32, y: u32) -> Color {
    let off = ((y * W + x) * 4) as usize;
    Color(u32::from_le_bytes([
        pixels[off],
        pixels[off + 1],
        pixels[off + 2],
        pixels[off + 3],
    ]))
}

pub(super) fn canvas_with(draw: impl FnOnce(&mut FramebufferCanvas<'_>)) -> Vec<u8> {
    let mut pixels = alloc::vec![0u8; (W * H * 4) as usize];
    let mut canvas = FramebufferCanvas::new(&mut pixels, W * 4, W, H);
    canvas.fill_rect(Rect::new(0.0, 0.0, W as f32, H as f32), BG);
    draw(&mut canvas);
    pixels
}

#[test]
fn a_chart_outlier_line_is_clipped_before_it_is_walked() {
    let pixels = canvas_with(|c| {
        c.push_clip(Rect::new(0.0, 0.0, 16.0, 16.0), Radii::ZERO);
        // Without clipping this is ~1e7 steps (and overflowed i32 before).
        c.draw_line(Point::new(0.0, 5.0), Point::new(3.0e9, 5.0), Color::WHITE);
        c.pop_clip();
    });
    assert_eq!(pixel(&pixels, 15, 5), Color::WHITE);
    assert_ne!(pixel(&pixels, 16, 5), Color::WHITE, "the clip holds");
}

#[test]
fn clip_pushes_past_the_stack_depth_stay_balanced() {
    let mut pixels = alloc::vec![0u8; (W * H * 4) as usize];
    let mut canvas = FramebufferCanvas::new(&mut pixels, W * 4, W, H);
    canvas.push_clip(Rect::new(0.0, 0.0, 8.0, 8.0), Radii::ZERO);
    for _ in 0..40 {
        canvas.push_clip(Rect::new(0.0, 0.0, 4.0, 4.0), Radii::all(1.0));
    }
    for _ in 0..40 {
        canvas.pop_clip();
    }
    assert_eq!(canvas.clip_rect(), Some(Rect::new(0.0, 0.0, 8.0, 8.0)));
}

#[test]
fn rounded_fill_and_stroke_have_crisp_sides_and_smooth_corners() {
    let (x, y, w, h) = (4u32, 3u32, 20u32, 14u32);
    let rect = Rect::new(x as f32, y as f32, w as f32, h as f32);
    let radii = Radii::all(6.0);
    let filled = canvas_with(|c| c.fill_round_rect(rect, radii, &INK.into()));
    assert_eq!(pixel(&filled, x, y), BG);
    assert_eq!(pixel(&filled, x + w - 1, y + h - 1), BG);
    assert_eq!(pixel(&filled, x + w / 2, y), INK);
    assert_eq!(pixel(&filled, x, y + h / 2), INK);
    assert_eq!(pixel(&filled, x + w / 2, y + h / 2), INK);
    assert!(between(pixel(&filled, x + 1, y + 1)), "the arc is blended");
    assert_eq!(pixel(&filled, x - 1, y + h / 2), BG, "nothing outside");

    let stroked = canvas_with(|c| c.stroke_round_rect(rect, radii, 1.0, &INK.into()));
    assert_eq!(pixel(&stroked, x + w / 2, y), INK);
    assert_eq!(pixel(&stroked, x + w - 1, y + h / 2), INK);
    assert_eq!(pixel(&stroked, x + w / 2, y + 1), BG, "one pixel wide");
    assert_eq!(pixel(&stroked, x + w / 2, y + h / 2), BG, "hollow");
    assert!(between(pixel(&stroked, x + 1, y + 1)), "the arc is blended");
    // Mirror images: all four corners match.
    for py in y..y + h {
        for px in x..x + w {
            let mirrored = (x + w - 1 - (px - x), y + h - 1 - (py - y));
            let (a, b) = (
                pixel(&stroked, px, py),
                pixel(&stroked, mirrored.0, mirrored.1),
            );
            assert_eq!(a, b, "({px}, {py})");
        }
    }
}

#[test]
fn a_gradient_runs_from_its_first_to_its_last_stop() {
    let rect = Rect::new(0.0, 0.0, W as f32, H as f32);
    let paint = Paint::linear(90.0, [Color::rgb(0, 0, 0), Color::rgb(255, 255, 255)]);
    let pixels = canvas_with(|c| c.fill_round_rect(rect, Radii::ZERO, &paint));
    let (left, right) = (pixel(&pixels, 0, 5), pixel(&pixels, W - 1, 5));
    assert!(left.r() < 8 && right.r() > 247, "{left:?} → {right:?}");
    for x in 1..W {
        assert!(
            pixel(&pixels, x, 5).r() >= pixel(&pixels, x - 1, 5).r(),
            "left to right"
        );
        assert_eq!(
            pixel(&pixels, x, 5),
            pixel(&pixels, x, 20),
            "constant down a column"
        );
    }
    let up = Paint::linear(0.0, [Color::rgb(0, 0, 0), Color::rgb(255, 255, 255)]);
    let pixels = canvas_with(|c| c.fill_round_rect(rect, Radii::ZERO, &up));
    assert!(
        pixel(&pixels, 3, H - 1).r() < pixel(&pixels, 3, 0).r(),
        "0° runs bottom to top"
    );
}

/// What `draw` gives inside an opacity group of `alpha`, and what drawing it
/// into a transparent layer and compositing that layer gives.
fn group_and_layer(alpha: f32, draw: impl Fn(&mut FramebufferCanvas<'_>)) -> (Vec<u8>, Vec<u8>) {
    let grouped = canvas_with(|c| {
        c.push_opacity(alpha);
        draw(c);
        c.pop_opacity();
    });
    let mut layer = alloc::vec![0u8; (W * H * 4) as usize];
    draw(&mut FramebufferCanvas::new(&mut layer, W * 4, W, H));
    let base = canvas_with(|_| {});
    let composite = base
        .as_chunks::<4>()
        .0
        .iter()
        .zip(layer.as_chunks::<4>().0)
        .flat_map(|(b, l)| {
            // The layer holds straight-alpha color; opaque shapes leave a = 255.
            let a = f32::from(l[3]) / 255.0 * alpha;
            let mix = |b: u8, l: u8| (f32::from(b) + (f32::from(l) - f32::from(b)) * a + 0.5) as u8;
            [mix(b[0], l[0]), mix(b[1], l[1]), mix(b[2], l[2]), 255]
        })
        .collect();
    (grouped, composite)
}

#[test]
fn an_opacity_group_equals_compositing_a_layer() {
    let (grouped, composite) = group_and_layer(0.5, |c| {
        c.fill_rect(Rect::new(2.0, 2.0, 12.0, 10.0), Color::rgb(250, 0, 0));
        // Overlapping shapes in one group do not show through each other.
        c.fill_rect(Rect::new(8.0, 6.0, 12.0, 10.0), Color::rgb(0, 0, 250));
    });
    for (i, (g, c)) in grouped
        .as_chunks::<4>()
        .0
        .iter()
        .zip(composite.as_chunks::<4>().0)
        .enumerate()
    {
        for ch in 0..3 {
            assert!(g[ch].abs_diff(c[ch]) <= 1, "pixel {i}: {g:?} vs {c:?}");
        }
    }
    assert_eq!(pixel(&grouped, 10, 8).r(), pixel(&grouped, 10, 8).r());
    let blue_over_red = pixel(&grouped, 10, 8);
    assert!(
        blue_over_red.r() < 10 && blue_over_red.b() > 120,
        "{blue_over_red:?}"
    );
}

#[test]
fn opacity_zero_draws_nothing_and_one_draws_everything() {
    let draw = |c: &mut FramebufferCanvas<'_>| c.fill_rect(Rect::new(2.0, 2.0, 9.0, 9.0), INK);
    assert_eq!(group_and_layer(0.0, draw).0, canvas_with(|_| {}));
    assert_eq!(group_and_layer(1.0, draw).0, canvas_with(draw));
}

#[test]
fn a_rounded_clip_keeps_drawing_inside_its_shape_and_nests() {
    let rect = Rect::new(4.0, 4.0, 20.0, 16.0);
    let clipped = canvas_with(|c| {
        c.push_clip(rect, Radii::all(6.0));
        c.push_clip(Rect::new(0.0, 0.0, 14.0, 24.0), Radii::all(3.0));
        c.fill_rect(Rect::new(0.0, 0.0, W as f32, H as f32), INK);
        c.pop_clip();
        c.pop_clip();
    });
    // The intersection of both rounded shapes, blended along their arcs.
    let outer = canvas_with(|c| c.fill_round_rect(rect, Radii::all(6.0), &INK.into()));
    let inner = canvas_with(|c| {
        c.fill_round_rect(
            Rect::new(0.0, 0.0, 14.0, 24.0),
            Radii::all(3.0),
            &INK.into(),
        )
    });
    let mut blended = 0;
    for y in 0..H {
        for x in 0..W {
            let (o, i, c) = (
                pixel(&outer, x, y),
                pixel(&inner, x, y),
                pixel(&clipped, x, y),
            );
            if o == INK && i == INK {
                assert_eq!(c, INK, "({x}, {y})");
            } else if o == BG || i == BG {
                assert_eq!(c, BG, "({x}, {y})");
            } else {
                assert!(between(c), "({x}, {y}): {c:?}");
                blended += 1;
            }
        }
    }
    assert!(blended > 0, "the arcs are anti-aliased");
}
