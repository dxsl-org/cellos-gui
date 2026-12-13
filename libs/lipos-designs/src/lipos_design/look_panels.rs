// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lipos drop-downs, popups and tabs.

use lipos::layout::{Point, Rect};
use lipos::node::RenderCtx;
use lipos::render::{BoxShadow, Color, Paint, Radii};
use lipos::theme::Elevation;

use super::LiposLook;

/// Switch knob diameter.
const KNOB: f32 = 12.0;

/// A switch: a compact pill, accent when on, with a white knob.
pub(super) fn switch(look: &LiposLook, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
    let theme = cx.theme;
    let round = Radii::all(track.h * 0.5);
    let fill = if on {
        theme.accent()
    } else {
        theme.slider_track()
    };
    cx.canvas.fill_round_rect(track, round, &Paint::from(fill));
    let inset = (track.h - KNOB) * 0.5;
    let x = if on {
        track.x + track.w - inset - KNOB
    } else {
        track.x + inset
    };
    let knob = Rect::new(x, track.y + inset, KNOB, KNOB);
    let shadow = BoxShadow {
        color: Color::rgba(0, 0, 0, 60),
        blur: 2.0,
        offset_x: 0.0,
        offset_y: 1.0,
    };
    cx.canvas.draw_shadow(knob, Radii::all(KNOB * 0.5), &shadow);
    cx.canvas
        .fill_round_rect(knob, Radii::all(KNOB * 0.5), &Paint::from(look.on_accent));
}

/// A slider: a thin rounded track, accent fill and a round knob with a soft shadow.
pub(super) fn slider(
    look: &LiposLook,
    cx: &mut RenderCtx<'_>,
    track: Rect,
    filled: Rect,
    thumb: Point,
    dragging: bool,
) {
    let theme = cx.theme;
    let tr = Radii::all(track.h.min(track.w) * 0.5);
    cx.canvas
        .fill_round_rect(track, tr, &Paint::from(theme.slider_track()));
    if filled.w > 0.0 && filled.h > 0.0 {
        cx.canvas
            .fill_round_rect(filled, tr, &Paint::from(theme.accent()));
    }
    let r = theme.metrics().thumb_radius;
    let k = Rect::new(thumb.x - r, thumb.y - r, r * 2.0, r * 2.0);
    let round = Radii::all(r);
    let alpha = if dragging { 110 } else { 70 };
    let shadow = BoxShadow {
        color: Color::rgba(0, 0, 0, alpha),
        blur: 4.0,
        offset_x: 0.0,
        offset_y: 1.0,
    };
    cx.canvas.draw_shadow(k, round, &shadow);
    cx.canvas.fill_round_rect(k, round, &Paint::from(look.knob));
    cx.canvas
        .stroke_round_rect(k, round, 1.0, &Paint::from(theme.border()));
    if dragging {
        let d = r * 0.8;
        let c = Rect::new(thumb.x - d * 0.5, thumb.y - d * 0.5, d, d);
        cx.canvas
            .fill_round_rect(c, Radii::all(d * 0.5), &Paint::from(theme.accent()));
    }
}

/// A drop-down: the button box with a small chevron in the secondary colour.
pub(super) fn dropdown(look: &LiposLook, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
    let theme = cx.theme;
    let (fill, edge) = if hovered {
        (theme.button_hovered(), look.border_hovered)
    } else {
        (theme.button_normal(), theme.border())
    };
    look.raised_box(cx, b, fill, edge, true);
    let cx0 = b.x + b.w - 14.0;
    let cy = b.y + b.h * 0.5;
    let c = theme.text_secondary();
    cx.canvas.stroke_line(
        Point::new(cx0 - 3.5, cy - 1.5),
        Point::new(cx0, cy + 2.0),
        1.5,
        c,
    );
    cx.canvas.stroke_line(
        Point::new(cx0, cy + 2.0),
        Point::new(cx0 + 3.5, cy - 1.5),
        1.5,
        c,
    );
    theme.text_primary()
}

/// A popup: raised panel, panel radius, deep soft shadow, hairline border.
pub(super) fn popup(look: &LiposLook, cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let shape = theme.shape();
    if let Some(shadow) = theme.elevation(Elevation::Popup) {
        cx.canvas.draw_shadow(b, shape.panel(), &shadow);
    }
    cx.canvas
        .fill_round_rect(b, shape.panel(), &Paint::from(look.raised));
    cx.canvas.stroke_round_rect(
        b,
        shape.panel(),
        shape.border_width,
        &Paint::from(theme.border()),
    );
}

/// A popup row: a quiet highlight when hovered, an accent tint when selected.
pub(super) fn popup_row(
    look: &LiposLook,
    cx: &mut RenderCtx<'_>,
    row: Rect,
    hovered: bool,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    let r = Radii::all(4.0);
    let row = Rect::new(row.x + 2.0, row.y + 1.0, row.w - 4.0, row.h - 2.0);
    if selected {
        cx.canvas
            .fill_round_rect(row, r, &Paint::from(theme.accent().with_alpha(51)));
    }
    if hovered {
        cx.canvas
            .fill_round_rect(row, r, &Paint::from(look.row_hovered));
    }
    theme.text_primary()
}

/// A tab: the selected one sits on a raised pill; the others are secondary.
pub(super) fn tab(
    look: &LiposLook,
    cx: &mut RenderCtx<'_>,
    tab: Rect,
    bar: Rect,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    if !selected {
        return theme.text_secondary();
    }
    let _ = bar;
    let pill = Rect::new(tab.x + 2.0, tab.y + 3.0, tab.w - 4.0, tab.h - 6.0);
    let r = theme.shape().control();
    cx.canvas
        .fill_round_rect(pill, r, &Paint::from(look.raised_hovered));
    cx.canvas
        .stroke_round_rect(pill, r, 1.0, &Paint::from(theme.border()));
    theme.text_primary()
}
