// SPDX-License-Identifier: MIT OR Apache-2.0
//! Radial gradients and layers on the CPU canvas.

extern crate alloc;
use alloc::vec::Vec;

use super::{Canvas, Color, FramebufferCanvas, LayerStyle, Paint, Radii};
use crate::layout::Rect;
use crate::math::Affine;

fn canvas_px(w: u32, h: u32) -> Vec<u8> {
    alloc::vec![255u8; (w * h * 4) as usize]
}

fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    buf[((y * w + x) * 4) as usize..][..4].try_into().unwrap()
}

#[test]
fn radial_gradient_runs_from_center_to_corners() {
    let mut buf = canvas_px(41, 41);
    let paint = Paint::radial([Color::rgb(255, 255, 255), Color::rgb(0, 0, 0)]);
    FramebufferCanvas::new(&mut buf, 41 * 4, 41, 41).fill_round_rect(
        Rect::new(0.0, 0.0, 41.0, 41.0),
        Radii::ZERO,
        &paint,
    );
    assert!(px(&buf, 41, 20, 20)[0] > 245, "white in the middle");
    assert!(px(&buf, 41, 0, 0)[0] < 12, "black at the corners");
    let mid = px(&buf, 41, 34, 34)[0];
    assert!((80..180).contains(&mid), "grey halfway: {mid}");
    // Rings: the same distance gives the same colour.
    assert_eq!(px(&buf, 41, 30, 20), px(&buf, 41, 20, 30));
}

#[test]
fn a_moved_half_transparent_layer_draws_moved_and_faded() {
    let mut buf = canvas_px(40, 20);
    let style = LayerStyle {
        opacity: 0.5,
        transform: Affine::translate(20.0, 0.0),
    };
    FramebufferCanvas::new(&mut buf, 160, 40, 20).paint_layer(
        Rect::new(0.0, 0.0, 20.0, 20.0),
        &style,
        &mut |c| {
            c.fill_rect(Rect::new(0.0, 0.0, 20.0, 20.0), Color::rgb(255, 0, 0));
        },
    );
    assert_eq!(
        px(&buf, 40, 5, 5),
        [255; 4],
        "nothing where it was laid out"
    );
    let p = px(&buf, 40, 30, 10);
    assert!(
        p[2] == 255 && (120..136).contains(&p[0]),
        "half red where it moved: {p:?}"
    );
}

#[test]
fn a_turned_layer_keeps_colours_and_coverage() {
    // A red square turned 45°: solid red in the middle, untouched corners,
    // blended edges in between.
    let mut buf = canvas_px(60, 60);
    let style = LayerStyle {
        opacity: 1.0,
        transform: Affine::rotate(45.0).about(crate::layout::Point::new(30.0, 30.0)),
    };
    FramebufferCanvas::new(&mut buf, 240, 60, 60).paint_layer(
        Rect::new(15.0, 15.0, 30.0, 30.0),
        &style,
        &mut |c| {
            c.fill_rect(Rect::new(15.0, 15.0, 30.0, 30.0), Color::rgb(255, 0, 0));
        },
    );
    assert_eq!(px(&buf, 60, 30, 30), [0, 0, 255, 255]);
    assert_eq!(
        px(&buf, 60, 17, 17),
        [255; 4],
        "the square's old corner is empty"
    );
    assert_eq!(px(&buf, 60, 30, 9)[2], 255, "its turned corner points up");
    let edge = (0..60)
        .map(|x| px(&buf, 60, x, 30)[1])
        .filter(|g| (20..235).contains(g))
        .count();
    assert!(edge >= 1, "anti-aliased edges");
}
