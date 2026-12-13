// SPDX-License-Identifier: MIT OR Apache-2.0
//! Material buttons, text fields, marks, switches, sliders and progress bars.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{BoxShadow, Color, Paint, Radii};

use super::MaterialLook;

/// The switch's track.
pub(super) const SWITCH_SIZE: Size = Size { w: 52.0, h: 32.0 };
/// The off switch's knob diameter.
const KNOB_OFF: f32 = 16.0;
/// The on switch's knob diameter.
const KNOB_ON: f32 = 24.0;
/// A linear progress indicator's thickness.
pub(super) const PROGRESS_THICKNESS: f32 = 4.0;
/// The check box's corner radius.
const CHECK_RADIUS: f32 = 2.0;
/// The radio ring is 2 px wider than the 18 px indicator square.
const RADIO_GROW: f32 = 2.0;
/// The slider thumb's halo while dragged, as a diameter.
const HALO: f32 = 40.0;
/// The slider thumb's resting shadow (elevation 1).
const THUMB_SHADOW: BoxShadow = BoxShadow {
    color: Color::rgba(0, 0, 0, 60),
    blur: 2.0,
    offset_x: 0.0,
    offset_y: 1.0,
};

/// A circle of diameter `d` around `c`.
fn circle(c: Point, d: f32) -> (Rect, Radii) {
    let r = d * 0.5;
    (Rect::new(c.x - r, c.y - r, d, d), Radii::all(r))
}

/// The centre of `b`.
fn centre(b: Rect) -> Point {
    Point::new(b.x + b.w * 0.5, b.y + b.h * 0.5)
}

/// A filled-tonal pill: secondary container under an on-secondary-container
/// state layer; the label takes on-secondary-container.
pub(super) fn button(
    look: &MaterialLook,
    cx: &mut RenderCtx<'_>,
    b: Rect,
    hovered: bool,
    pressed: bool,
) -> Color {
    let theme = cx.theme;
    let pill = Radii::all(b.h * 0.5);
    let label = look.on_secondary_container;
    cx.canvas
        .fill_round_rect(b, pill, &Paint::from(theme.button_normal()));
    let state = theme.state_layer();
    let alpha = if pressed {
        state.pressed
    } else if hovered {
        state.hover
    } else {
        0
    };
    if alpha > 0 {
        cx.canvas
            .fill_round_rect(b, pill, &Paint::from(label.with_alpha(alpha)));
    }
    label
}

/// A filled field: the input fill with rounded top corners over an active
/// indicator, 1 px on-surface-variant, 2 px accent when focused.
pub(super) fn text_field(cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
    let theme = cx.theme;
    let r = theme.shape().control_radius;
    let top = Radii {
        top_left: r,
        top_right: r,
        bottom_right: 0.0,
        bottom_left: 0.0,
    };
    let (bg, line, thick) = if focused {
        (theme.input_focused_bg(), theme.input_focused_border(), 2.0)
    } else {
        (theme.input_bg(), theme.text_secondary(), 1.0)
    };
    cx.canvas.fill_round_rect(b, top, &Paint::from(bg));
    cx.canvas
        .fill_rect(Rect::new(b.x, b.y + b.h - thick, b.w, thick), line);
}

/// An 18 px box with 2 px corners: an on-surface-variant outline when off,
/// accent-filled with an on-primary check when on.
pub(super) fn check_box(look: &MaterialLook, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
    let theme = cx.theme;
    let radii = Radii::all(CHECK_RADIUS);
    let stroke = theme.metrics().indicator_stroke;
    if !checked {
        cx.canvas
            .stroke_round_rect(b, radii, stroke, &Paint::from(theme.text_secondary()));
        return;
    }
    let accent = theme.accent();
    cx.canvas.fill_round_rect(b, radii, &Paint::from(accent));
    let mark = look.on_accent(accent);
    // The check of an 18 px box, scaled to the box.
    let s = b.w / 18.0;
    let at = |x: f32, y: f32| Point::new(b.x + x * s, b.y + y * s);
    let mid = at(7.5, 12.5);
    cx.canvas.stroke_line(at(4.5, 9.5), mid, stroke, mark);
    cx.canvas.stroke_line(mid, at(13.5, 5.5), stroke, mark);
}

/// A 20 px ring, on-surface-variant when off, accent with a 10 px dot when on.
pub(super) fn radio(cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
    let theme = cx.theme;
    let c = centre(b);
    let d = b.w + RADIO_GROW;
    let (ring, round) = circle(c, d);
    let color = if selected {
        theme.accent()
    } else {
        theme.text_secondary()
    };
    let stroke = theme.metrics().indicator_stroke;
    cx.canvas
        .stroke_round_rect(ring, round, stroke, &Paint::from(color));
    if selected {
        let (dot, round) = circle(c, d * 0.5);
        cx.canvas.fill_round_rect(dot, round, &Paint::from(color));
    }
}

/// A 52×32 pill: off, a container track with an outline edge and a small
/// outline knob; on, an accent track with a large on-primary knob.
pub(super) fn switch(look: &MaterialLook, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
    let theme = cx.theme;
    let pill = Radii::all(track.h * 0.5);
    // Knob centres sit a half-height in from either end.
    let y = track.y + track.h * 0.5;
    if on {
        let accent = theme.accent();
        cx.canvas.fill_round_rect(track, pill, &Paint::from(accent));
        let c = Point::new(track.x + track.w - track.h * 0.5, y);
        let (knob, round) = circle(c, KNOB_ON);
        cx.canvas
            .fill_round_rect(knob, round, &Paint::from(look.on_accent(accent)));
    } else {
        let edge = look.outline;
        cx.canvas
            .fill_round_rect(track, pill, &Paint::from(look.surface_container_highest));
        cx.canvas
            .stroke_round_rect(track, pill, 2.0, &Paint::from(edge));
        let (knob, round) = circle(Point::new(track.x + track.h * 0.5, y), KNOB_OFF);
        cx.canvas.fill_round_rect(knob, round, &Paint::from(edge));
    }
}

/// A rounded 4 px track, accent up to the value, and a round accent thumb
/// with a 12 % halo while dragged.
pub(super) fn slider(
    cx: &mut RenderCtx<'_>,
    track: Rect,
    filled: Rect,
    thumb: Point,
    dragging: bool,
) {
    let theme = cx.theme;
    let accent = theme.accent();
    let round = Radii::all(track.w.min(track.h) * 0.5);
    cx.canvas
        .fill_round_rect(track, round, &Paint::from(theme.slider_track()));
    if filled.w > 0.0 && filled.h > 0.0 {
        cx.canvas
            .fill_round_rect(filled, round, &Paint::from(accent));
    }
    if dragging {
        let (halo, r) = circle(thumb, HALO);
        let layer = accent.with_alpha(theme.state_layer().pressed);
        cx.canvas.fill_round_rect(halo, r, &Paint::from(layer));
    }
    let (knob, r) = circle(thumb, theme.metrics().thumb_radius * 2.0);
    cx.canvas.draw_shadow(knob, r, &THUMB_SHADOW);
    cx.canvas.fill_round_rect(knob, r, &Paint::from(accent));
}

/// A linear indicator: a rounded track with a rounded fill.
pub(super) fn progress(
    cx: &mut RenderCtx<'_>,
    b: Rect,
    fill: Rect,
    track: Color,
    fill_color: Color,
) {
    let round = Radii::all(b.w.min(b.h) * 0.5);
    cx.canvas.fill_round_rect(b, round, &Paint::from(track));
    if fill.w > 0.0 && fill.h > 0.0 {
        cx.canvas
            .fill_round_rect(fill, round, &Paint::from(fill_color));
    }
}
