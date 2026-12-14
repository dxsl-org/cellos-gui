// SPDX-License-Identifier: MIT OR Apache-2.0
//! The caption buttons' glyphs: Windows 11's 10-px shapes, with strokes a
//! whole number of device pixels wide wherever they land.

use crate::canvas::{Canvas, Color};
use crate::layout::{Point, Rect};

/// A glyph's side in pixels, strokes included.
pub(super) const SIDE: f32 = 10.0;

/// Which caption glyph.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Minimize,
    Maximize,
    /// A square with another behind it.
    Restore,
    Close,
}

/// Draw `glyph` centred in `button`.
///
/// A stroke is `round(scale)` device pixels (at least one) wherever it
/// lands: every edge is first put on a device pixel, then a stroke is that
/// many device pixels wide (a 1-px stroke at 125 % would round to 1 or 2
/// pixels by position, and an edge exactly between two pixels either way).
pub(super) fn draw(canvas: &mut dyn Canvas, glyph: Glyph, button: Rect, ink: Color) {
    let scale = canvas.scale();
    let snap = |v: f32| libm::roundf(v * scale) / scale;
    let w = libm::roundf(scale).max(1.0) / scale;
    let (l, t) = (
        snap(libm::roundf(button.x + (button.w - SIDE) / 2.0)),
        snap(libm::roundf(button.y + (button.h - SIDE) / 2.0)),
    );
    let (r, b) = (snap(l + SIDE), snap(t + SIDE));
    // The last device column and the X's far row: a scaled canvas stacks
    // `round(scale)` 1-px lines down the minor axis, so its far row is one
    // stroke short of the box's bottom.
    let (last, far) = (r - 1.0 / scale, b - w);
    let mut bar = |x: f32, y: f32, bw: f32, bh: f32| canvas.fill_rect(Rect::new(x, y, bw, bh), ink);
    match glyph {
        Glyph::Minimize => bar(l, snap(t + SIDE / 2.0), r - l, w),
        Glyph::Maximize => frame(&mut bar, (l, t, r, b), w),
        Glyph::Restore => {
            let (front_r, back_b) = (snap(l + SIDE - 2.0), snap(t + SIDE - 2.0));
            frame(&mut bar, (l, snap(t + 2.0), front_r, b), w);
            let back_l = snap(l + 2.0);
            bar(back_l, t, r - back_l, w);
            bar(r - w, t + w, w, back_b - t - w);
        }
        Glyph::Close => {
            canvas.draw_line(Point::new(l, t), Point::new(last, far), ink);
            canvas.draw_line(Point::new(l, far), Point::new(last, t), ink);
        }
    }
}

/// The outline of the box from (`l`, `t`) to (`r`, `b`) in strokes `w` wide,
/// its sides not overlapping (a translucent ink stays even).
fn frame(bar: &mut impl FnMut(f32, f32, f32, f32), (l, t, r, b): (f32, f32, f32, f32), w: f32) {
    bar(l, t, r - l, w);
    bar(l, b - w, r - l, w);
    bar(l, t + w, w, b - t - 2.0 * w);
    bar(r - w, t + w, w, b - t - 2.0 * w);
}
