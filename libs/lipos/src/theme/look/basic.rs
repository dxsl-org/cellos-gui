// SPDX-License-Identifier: MIT OR Apache-2.0
//! The basic look: flat controls in the theme's colours with its shape
//! tokens. Each function is one [`Look`](super::Look) default, public so a
//! design can fall back to it.

use crate::canvas::{Color, Paint, Radii};
use crate::layout::{Point, Rect, Size};
use crate::node::RenderCtx;

mod panels;
pub use panels::{dropdown, focus_ring, popup, popup_row, scrollbar, tab, tab_bar};

/// A switch's track.
pub const SWITCH_SIZE: Size = Size { w: 36.0, h: 20.0 };
/// A switch's knob diameter.
const KNOB: f32 = 14.0;
/// A progress bar's thickness.
pub const PROGRESS_THICKNESS: f32 = 20.0;

/// Fill `b` with `bg` and outline it, both with the control radius.
fn control_box(cx: &mut RenderCtx<'_>, b: Rect, bg: Color, edge: Color) {
    let shape = cx.theme.shape();
    cx.canvas
        .fill_round_rect(b, shape.control(), &Paint::from(bg));
    cx.canvas
        .stroke_round_rect(b, shape.control(), shape.border_width, &Paint::from(edge));
}

/// [`Look::button`](super::Look::button): a filled box in the button colours.
pub fn button(cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
    let theme = cx.theme;
    let bg = if pressed {
        theme.button_pressed()
    } else if hovered {
        theme.button_hovered()
    } else {
        theme.button_normal()
    };
    control_box(cx, b, bg, theme.border());
    theme.text_primary()
}

/// [`Look::text_field`](super::Look::text_field): the input colours, accent edge when focused.
pub fn text_field(cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
    let theme = cx.theme;
    let (bg, edge) = if focused {
        (theme.input_focused_bg(), theme.input_focused_border())
    } else {
        (theme.input_bg(), theme.border())
    };
    control_box(cx, b, bg, edge);
}

/// [`Look::check_box`](super::Look::check_box): a box with a two-stroke check mark.
pub fn check_box(cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
    let theme = cx.theme;
    control_box(cx, b, theme.input_bg(), theme.border());
    if checked {
        let side = b.w;
        let check = theme.check_color();
        let stroke = theme.metrics().indicator_stroke;
        let (x1, y1) = (b.x + b.w, b.y + b.h);
        // Insets proportional to the box (3.5 and 4 px in a 16 px box).
        let (ix, iy) = (side * 0.21875, side * 0.25);
        let start = Point::new(b.x + ix, b.y + side * 0.5);
        let mid = Point::new(b.x + side * 0.4, y1 - iy);
        let end = Point::new(x1 - ix, b.y + iy);
        cx.canvas.stroke_line(start, mid, stroke, check);
        cx.canvas.stroke_line(mid, end, stroke, check);
    }
}

/// [`Look::radio`](super::Look::radio): a ring with a dot in its middle half.
pub fn radio(cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
    let theme = cx.theme;
    let d = b.w;
    let round = Radii::all(d * 0.5);
    cx.canvas
        .fill_round_rect(b, round, &Paint::from(theme.input_bg()));
    let edge = theme.shape().border_width;
    cx.canvas
        .stroke_round_rect(b, round, edge, &Paint::from(theme.border()));
    if selected {
        // The mark fills the middle half of the dot.
        let inset = d * 0.25;
        let inner = Rect::new(b.x + inset, b.y + inset, d * 0.5, d * 0.5);
        cx.canvas.fill_round_rect(
            inner,
            Radii::all(d * 0.25),
            &Paint::from(theme.check_color()),
        );
    }
}

/// [`Look::switch`](super::Look::switch): a pill track, accent when on, with a round knob.
pub fn switch(cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
    let theme = cx.theme;
    let round = Radii::all(track.h * 0.5);
    let fill = if on {
        theme.accent()
    } else {
        theme.slider_track()
    };
    cx.canvas.fill_round_rect(track, round, &Paint::from(fill));
    cx.canvas
        .stroke_round_rect(track, round, 1.0, &Paint::from(theme.border()));
    let inset = (track.h - KNOB) * 0.5;
    let x = if on {
        track.x + track.w - inset - KNOB
    } else {
        track.x + inset
    };
    let knob = Rect::new(x, track.y + inset, KNOB, KNOB);
    cx.canvas
        .fill_round_rect(knob, Radii::all(KNOB * 0.5), &Paint::from(theme.surface()));
}

/// [`Look::slider`](super::Look::slider): a flat track and a square thumb.
pub fn slider(cx: &mut RenderCtx<'_>, track: Rect, filled: Rect, thumb: Point, dragging: bool) {
    let theme = cx.theme;
    cx.canvas.fill_rect(track, theme.slider_track());
    if filled.w > 0.0 && filled.h > 0.0 {
        cx.canvas.fill_rect(filled, theme.accent());
    }
    // A small square with a thin border.
    let r = theme.metrics().thumb_radius;
    let square = Rect::new(thumb.x - r, thumb.y - r, r * 2.0, r * 2.0);
    let color = if dragging {
        theme.button_pressed()
    } else {
        theme.accent()
    };
    cx.canvas.fill_rect(square, color);
    let border = theme.border();
    let (l, t, r, bt) = (square.x, square.y, square.x + square.w, square.y + square.h);
    for (a, z) in [
        (Point::new(l, t), Point::new(r, t)),
        (Point::new(r, t), Point::new(r, bt)),
        (Point::new(r, bt), Point::new(l, bt)),
        (Point::new(l, bt), Point::new(l, t)),
    ] {
        cx.canvas.draw_line(a, z, border);
    }
}

/// [`Look::progress`](super::Look::progress): a flat track and fill.
pub fn progress(cx: &mut RenderCtx<'_>, b: Rect, fill: Rect, track: Color, fill_color: Color) {
    cx.canvas.fill_rect(b, track);
    if fill.w > 0.0 && fill.h > 0.0 {
        cx.canvas.fill_rect(fill, fill_color);
    }
}
