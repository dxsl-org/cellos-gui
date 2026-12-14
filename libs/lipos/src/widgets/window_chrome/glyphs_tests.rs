// SPDX-License-Identifier: MIT OR Apache-2.0
//! Caption button size and glyph geometry, at 100 % and fractional scales.

extern crate alloc;

use crate::platform::WindowState;
use crate::testing::Harness;
use crate::widgets::{FlexBox, TitleBarButtons};

/// The pixels of a `w`-wide BGRA frame that differ from its top-left pixel.
fn inked(frame: &[u8], w: usize) -> impl Fn(usize, usize) -> bool + '_ {
    let (pixels, _) = frame.as_chunks::<4>();
    move |x, y| pixels[y * w + x] != pixels[0]
}

/// The box around the inked pixels within columns `x0..x1` (left, top,
/// width, height) and how many pixels that is.
fn ink(frame: &[u8], w: usize, x0: usize, x1: usize) -> (usize, usize, usize, usize, usize) {
    let on = inked(frame, w);
    let (mut l, mut t, mut r, mut b, mut n) = (usize::MAX, usize::MAX, 0, 0, 0);
    for y in 0..frame.len() / 4 / w {
        for x in (x0..x1).filter(|&x| on(x, y)) {
            (l, t, r, b, n) = (l.min(x), t.min(y), r.max(x), b.max(y), n + 1);
        }
    }
    (l, t, r + 1 - l, b + 1 - t, n)
}

#[test]
fn title_buttons_have_the_fluent_size_and_crisp_glyphs() {
    let mut h = Harness::new(TitleBarButtons::new(), (138, 40));
    let frame = h.frame();
    assert_eq!(TitleBarButtons::HEIGHT, 32.0);
    // Glyphs 10 px across in strokes one pixel wide, centred in 46 × 32
    // (the buttons keep that height in a taller window).
    let (x, y, w, hh, n) = ink(&frame, 138, 0, 46);
    assert_eq!((x, y, w, hh, n), (18, 16, 10, 1, 10), "minimize");
    let (x, y, w, hh, n) = ink(&frame, 138, 46, 92);
    assert_eq!((x, y, w, hh, n), (64, 11, 10, 10, 36), "maximize");
    let (x, y, w, hh, _) = ink(&frame, 138, 92, 138);
    assert_eq!((x, y, w, hh), (110, 11, 10, 10), "close");
}

#[test]
fn tall_title_buttons_centre_their_glyphs() {
    let buttons = TitleBarButtons::new().height(TitleBarButtons::HEIGHT_TALL);
    let mut h = Harness::new(buttons, (138, 60));
    let frame = h.frame();
    // Centred in 46 × 48: the glyph box starts 19 px down.
    let (_, y, ..) = ink(&frame, 138, 46, 92);
    assert_eq!(y, 19);
}

/// Every side of the maximize frame is `round(scale)` pixels thick, and the
/// minimize bar too, wherever the buttons sit (a 1-px stroke at a fractional
/// scale rounds to 1 or 2 pixels by position unless sized for it).
#[test]
fn strokes_keep_one_width_at_fractional_scales() {
    for scale in [1.25_f32, 1.5, 1.75, 2.0] {
        let stroke = libm::roundf(scale) as usize;
        for shift in 0..4 {
            let row = FlexBox::row()
                .child(FlexBox::row().width(shift as f32))
                .child(TitleBarButtons::new());
            let width = libm::ceilf((shift as f32 + 138.0) * scale) as usize;
            let mut h = Harness::with_scale(row, (width as u32, 60), scale);
            let frame = h.frame();
            let on = inked(&frame, width);
            let button = |i: f32| libm::roundf((shift as f32 + 46.0 * i) * scale) as usize;
            let at = alloc::format!("scale {scale}, shift {shift}");

            let (l, t, w, hh, _) = ink(&frame, width, button(1.0), button(2.0));
            let (cx, cy) = (l + w / 2, t + hh / 2);
            let run = |xs: &mut dyn Iterator<Item = (usize, usize)>| {
                xs.take_while(|&(x, y)| on(x, y)).count()
            };
            assert_eq!(run(&mut (t..).map(|y| (cx, y))), stroke, "top, {at}");
            assert_eq!(
                run(&mut (0..t + hh).rev().map(|y| (cx, y))),
                stroke,
                "bottom, {at}"
            );
            assert_eq!(run(&mut (l..).map(|x| (x, cy))), stroke, "left, {at}");
            assert_eq!(
                run(&mut (0..l + w).rev().map(|x| (x, cy))),
                stroke,
                "right, {at}"
            );

            let (.., minimize_h, _) = ink(&frame, width, button(0.0), button(1.0));
            assert_eq!(minimize_h, stroke, "minimize, {at}");
            // The X fills the same box as the frame.
            let (.., close_w, close_h, _) = ink(&frame, width, button(2.0), button(3.0));
            assert_eq!((close_w, close_h), (w, hh), "close, {at}");
            // Restore fills it too.
            h.app().set_window_state(WindowState::Maximized);
            let frame = h.frame();
            let restore = ink(&frame, width, button(1.0), button(2.0));
            assert_eq!((restore.2, restore.3), (w, hh), "restore, {at}");
        }
    }
}
