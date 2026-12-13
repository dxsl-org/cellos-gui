// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cupertino's check boxes, radios, switches and sliders: accent-filled when
//! on, white knobs with a soft shadow.

use lipos::layout::{Point, Rect};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};

use super::look::raised;
use super::CupertinoLook;
use crate::skin::on;

/// A check box's corner radius.
const BOX_RADIUS: f32 = 4.0;
/// The gap between a switch's track and its knob.
const KNOB_INSET: f32 = 2.0;

/// A knob (switch) or thumb (slider): a soft shadow, `fill` and a hairline
/// edge.
fn knob(cx: &mut RenderCtx<'_>, look: &CupertinoLook, b: Rect, fill: Color) {
    let round = Radii::all(b.w * 0.5);
    cx.canvas.draw_shadow(b, round, &look.knob_shadow);
    cx.canvas.fill_round_rect(b, round, &Paint::from(fill));
    let edge = cx.theme.border().with_alpha(0x80);
    cx.canvas
        .stroke_round_rect(b, round, 0.5, &Paint::from(edge));
}

/// An accent mark's fill with the control shadow; returns the colour of what
/// goes on it.
fn accent_fill(cx: &mut RenderCtx<'_>, look: &CupertinoLook, b: Rect, radii: Radii) -> Color {
    let accent = cx.theme.accent();
    cx.canvas.draw_shadow(b, radii, &look.control_shadow);
    cx.canvas.fill_round_rect(b, radii, &Paint::from(accent));
    on(accent)
}

/// A check box: a raised box when off, an accent box with a check when on.
pub(super) fn check_box(look: &CupertinoLook, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
    let theme = cx.theme;
    let radii = Radii::all(BOX_RADIUS);
    if !checked {
        raised(cx, look, b, radii, theme.button_normal());
        return;
    }
    let mark = accent_fill(cx, look, b, radii);
    let s = b.w;
    let stroke = theme.metrics().indicator_stroke;
    let start = Point::new(b.x + s * 0.26, b.y + s * 0.52);
    let mid = Point::new(b.x + s * 0.43, b.y + s * 0.70);
    let end = Point::new(b.x + s * 0.74, b.y + s * 0.29);
    cx.canvas.stroke_line(start, mid, stroke, mark);
    cx.canvas.stroke_line(mid, end, stroke, mark);
}

/// A radio: a raised circle when off, an accent circle with a dot when on.
pub(super) fn radio(look: &CupertinoLook, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
    let d = b.w;
    let round = Radii::all(d * 0.5);
    if !selected {
        raised(cx, look, b, round, cx.theme.button_normal());
        return;
    }
    let mark = accent_fill(cx, look, b, round);
    // A 6 px dot in a 14 px circle.
    let dot = d * 3.0 / 7.0;
    let inset = (d - dot) * 0.5;
    let inner = Rect::new(b.x + inset, b.y + inset, dot, dot);
    cx.canvas
        .fill_round_rect(inner, Radii::all(dot * 0.5), &Paint::from(mark));
}

/// A switch: an accent pill when on, a grey one with a hairline when off,
/// and a round knob at the matching end.
pub(super) fn switch(look: &CupertinoLook, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
    let theme = cx.theme;
    let round = Radii::all(track.h * 0.5);
    if on {
        cx.canvas
            .fill_round_rect(track, round, &Paint::from(theme.accent()));
    } else {
        cx.canvas
            .fill_round_rect(track, round, &Paint::from(look.switch_off));
        let edge = theme.border().with_alpha(0xA0);
        cx.canvas
            .stroke_round_rect(track, round, 1.0, &Paint::from(edge));
    }
    let d = track.h - KNOB_INSET * 2.0;
    let x = if on {
        track.x + track.w - KNOB_INSET - d
    } else {
        track.x + KNOB_INSET
    };
    knob(
        cx,
        look,
        Rect::new(x, track.y + KNOB_INSET, d, d),
        look.knob,
    );
}

/// A slider: a rounded grey track, its accent part and a round knob.
pub(super) fn slider(
    look: &CupertinoLook,
    cx: &mut RenderCtx<'_>,
    (track, filled): (Rect, Rect),
    thumb: Point,
    dragging: bool,
) {
    let theme = cx.theme;
    let round = Radii::all(track.h.min(track.w) * 0.5);
    cx.canvas
        .fill_round_rect(track, round, &Paint::from(theme.slider_track()));
    if filled.w > 0.0 && filled.h > 0.0 {
        cx.canvas
            .fill_round_rect(filled, round, &Paint::from(theme.accent()));
    }
    let r = theme.metrics().thumb_radius;
    let b = Rect::new(thumb.x - r, thumb.y - r, r * 2.0, r * 2.0);
    let fill = if dragging {
        look.knob_pressed
    } else {
        look.knob
    };
    knob(cx, look, b, fill);
}
