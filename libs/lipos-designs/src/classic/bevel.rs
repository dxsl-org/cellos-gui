// SPDX-License-Identifier: MIT OR Apache-2.0
//! Crisp pixel drawing for the classic look: 3D bevels, dotted rectangles
//! and pixel runs, all snapped to whole pixels and drawn with `fill_rect`.

use lipos::layout::Rect;
use lipos::node::RenderCtx;
use lipos::render::Color;

use super::ClassicLook;

/// `v` rounded to the nearest whole pixel (core has no `f32::round`).
pub(super) fn px(v: f32) -> f32 {
    let v = v + 0.5;
    let i = v as i32;
    (if (i as f32) > v { i - 1 } else { i }) as f32
}

/// `r` with every edge on a whole pixel.
pub(super) fn snap(r: Rect) -> Rect {
    let (x, y) = (px(r.x), px(r.y));
    Rect::new(x, y, px(r.x + r.w) - x, px(r.y + r.h) - y)
}

/// `r` shrunk by `d` on every side.
pub(super) fn inset(r: Rect, d: f32) -> Rect {
    Rect::new(
        r.x + d,
        r.y + d,
        (r.w - 2.0 * d).max(0.0),
        (r.h - 2.0 * d).max(0.0),
    )
}

/// A filled pixel rectangle; nothing when empty.
pub(super) fn fill(cx: &mut RenderCtx<'_>, x: f32, y: f32, w: f32, h: f32, color: Color) {
    if w > 0.0 && h > 0.0 {
        cx.canvas.fill_rect(Rect::new(x, y, w, h), color);
    }
}

/// A 1 px frame on the inside of `r`: `tl` along the top and left, `br`
/// along the bottom and right (owning the bottom-left and top-right corners,
/// as classic edges do).
pub(super) fn frame(cx: &mut RenderCtx<'_>, r: Rect, tl: Color, br: Color) {
    if r.w < 1.0 || r.h < 1.0 {
        return;
    }
    let (x1, y1) = (r.x + r.w - 1.0, r.y + r.h - 1.0);
    fill(cx, r.x, r.y, r.w - 1.0, 1.0, tl);
    fill(cx, r.x, r.y, 1.0, r.h - 1.0, tl);
    fill(cx, r.x, y1, r.w, 1.0, br);
    fill(cx, x1, r.y, 1.0, r.h, br);
}

/// A raised 2 px bevel around `r` filled with `face` (buttons, thumbs, knobs).
pub(super) fn raised(cx: &mut RenderCtx<'_>, look: &ClassicLook, r: Rect, face: Color) {
    let r = snap(r);
    fill(cx, r.x, r.y, r.w, r.h, face);
    frame(cx, r, look.highlight, look.dark_shadow);
    frame(cx, inset(r, 1.0), look.light, look.shadow);
}

/// A sunken 2 px bevel around `r` filled with `well` (fields, boxes, troughs).
pub(super) fn sunken(cx: &mut RenderCtx<'_>, look: &ClassicLook, r: Rect, well: Color) {
    let r = snap(r);
    fill(cx, r.x, r.y, r.w, r.h, well);
    frame(cx, r, look.shadow, look.highlight);
    frame(cx, inset(r, 1.0), look.dark_shadow, look.light);
}

/// A 1 px dotted rectangle on the inside of `r`, every other pixel.
pub(super) fn dotted(cx: &mut RenderCtx<'_>, r: Rect, color: Color) {
    let r = snap(r);
    if r.w < 1.0 || r.h < 1.0 {
        return;
    }
    let (x1, y1) = (r.x + r.w - 1.0, r.y + r.h - 1.0);
    let mut x = r.x;
    while x <= x1 {
        fill(cx, x, r.y, 1.0, 1.0, color);
        fill(cx, x, y1, 1.0, 1.0, color);
        x += 2.0;
    }
    let mut y = r.y + 2.0;
    while y < y1 {
        fill(cx, r.x, y, 1.0, 1.0, color);
        fill(cx, x1, y, 1.0, 1.0, color);
        y += 2.0;
    }
}
