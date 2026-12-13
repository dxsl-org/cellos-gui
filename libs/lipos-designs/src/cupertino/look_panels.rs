// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cupertino's pop-up buttons, menus, segmented tabs and focus glow.

use lipos::layout::{Point, Rect};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::Elevation;

use super::look::{button_fill, raised};
use super::CupertinoLook;
use crate::skin::on;

/// A highlighted menu row's corner radius.
const ROW_RADIUS: f32 = 4.0;
/// How far a highlighted menu row sits inside the row the widget gives.
const ROW_INSET: f32 = 2.0;
/// The segmented container's corner radius and its inset in the tab bar.
const SEGMENTS_RADIUS: f32 = 6.0;
const SEGMENTS_INSET: f32 = 3.0;
/// The selected segment's inset in the container.
const SEGMENT_INSET: f32 = 2.0;

/// An up/down chevron pair of half-width `w`, `gap` apart, centred on `c`.
fn chevrons(cx: &mut RenderCtx<'_>, c: Point, w: f32, gap: f32, color: Color) {
    let stroke = 1.5;
    for dir in [-1.0, 1.0] {
        let y = c.y + dir * gap;
        let tip = Point::new(c.x, y + dir * w);
        cx.canvas
            .stroke_line(Point::new(c.x - w, y), tip, stroke, color);
        cx.canvas
            .stroke_line(tip, Point::new(c.x + w, y), stroke, color);
    }
}

/// A check mark of side `s` with its top-left at `at`.
fn check(cx: &mut RenderCtx<'_>, at: Point, s: f32, color: Color) {
    let start = Point::new(at.x, at.y + s * 0.55);
    let mid = Point::new(at.x + s * 0.35, at.y + s * 0.9);
    let end = Point::new(at.x + s, at.y + s * 0.1);
    cx.canvas.stroke_line(start, mid, 1.6, color);
    cx.canvas.stroke_line(mid, end, 1.6, color);
}

/// A pop-up button: push-button chrome with an accent stepper on the right.
pub(super) fn dropdown(
    look: &CupertinoLook,
    cx: &mut RenderCtx<'_>,
    b: Rect,
    hovered: bool,
) -> Color {
    let theme = cx.theme;
    raised(
        cx,
        look,
        b,
        theme.shape().control(),
        button_fill(theme, hovered, false),
    );
    let side = (b.h - 8.0).min(20.0);
    let inset = (b.h - side) * 0.5;
    let pad = inset.min(4.0);
    let stepper = Rect::new(b.x + b.w - pad - side, b.y + inset, side, side);
    let accent = theme.accent();
    cx.canvas
        .fill_round_rect(stepper, Radii::all(ROW_RADIUS), &Paint::from(accent));
    let c = Point::new(stepper.x + side * 0.5, stepper.y + side * 0.5);
    chevrons(cx, c, side * 0.16, side * 0.08, on(accent));
    theme.text_primary()
}

/// A menu panel: the surface, panel radius, a soft wide shadow and a hairline.
pub(super) fn popup(cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let radii = theme.shape().panel();
    if let Some(shadow) = theme.elevation(Elevation::Popup) {
        cx.canvas.draw_shadow(b, radii, &shadow);
    }
    cx.canvas
        .fill_round_rect(b, radii, &Paint::from(theme.surface()));
    let edge = theme.shape().border_width;
    cx.canvas
        .stroke_round_rect(b, radii, edge, &Paint::from(theme.border()));
}

/// A menu row: accent highlight under the pointer, a check on the current one.
pub(super) fn popup_row(cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
    let theme = cx.theme;
    let fg = if hovered {
        let accent = theme.accent();
        let r = Rect::new(row.x + ROW_INSET, row.y, row.w - ROW_INSET * 2.0, row.h);
        cx.canvas
            .fill_round_rect(r, Radii::all(ROW_RADIUS), &Paint::from(accent));
        on(accent)
    } else {
        theme.text_primary()
    };
    if selected {
        let s = 9.0;
        let at = Point::new(
            row.x + row.w - ROW_INSET - 8.0 - s,
            row.y + (row.h - s) * 0.5,
        );
        check(cx, at, s, fg);
    }
    fg
}

/// One segment of the segmented control the tab bar is; the first draws the
/// container's rounded start, each later one bridges the join to the last.
pub(super) fn tab(
    look: &CupertinoLook,
    cx: &mut RenderCtx<'_>,
    tab: Rect,
    bar: Rect,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    let c = Rect::new(
        tab.x,
        bar.y + SEGMENTS_INSET,
        tab.w,
        bar.h - SEGMENTS_INSET * 2.0,
    );
    cx.canvas
        .fill_round_rect(c, Radii::all(SEGMENTS_RADIUS), &Paint::from(look.segment));
    if tab.x > bar.x + 0.5 {
        // Fill the corners the two rounded segments leave at the join; the
        // strips stay clear of the selected segments' insets.
        let (r, i) = (SEGMENTS_RADIUS, SEGMENT_INSET);
        let bottom = c.y + c.h - i;
        cx.canvas
            .fill_rect(Rect::new(tab.x - r, c.y, r * 2.0, i), look.segment);
        cx.canvas
            .fill_rect(Rect::new(tab.x - r, bottom, r * 2.0, i), look.segment);
        cx.canvas
            .fill_rect(Rect::new(tab.x - i, c.y, i * 2.0, c.h), look.segment);
    }
    if selected {
        let i = SEGMENT_INSET;
        let s = Rect::new(c.x + i, c.y + i, c.w - i * 2.0, c.h - i * 2.0);
        let radii = Radii::all(SEGMENTS_RADIUS - i);
        cx.canvas.draw_shadow(s, radii, &look.control_shadow);
        cx.canvas
            .fill_round_rect(s, radii, &Paint::from(look.segment_selected));
    }
    theme.text_primary()
}

/// The focus glow: the ring token's translucent accent, in a band
/// `width` wide just outside the bounds (`offset` further out), rounded like
/// a control.
pub(super) fn focus_ring(look: &CupertinoLook, cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let ring = theme.focus_ring();
    let color = if ring.color.a() == 255 {
        // The system accent replaced the half-opaque token colour.
        ring.color.with_alpha(look.glow)
    } else {
        ring.color
    };
    let grow = ring.offset + ring.width;
    let radii = if ring.follows_shape {
        Radii::all((theme.shape().control_radius + grow).max(0.0))
    } else {
        Radii::ZERO
    };
    let outer = Rect::new(b.x - grow, b.y - grow, b.w + grow * 2.0, b.h + grow * 2.0);
    cx.canvas
        .stroke_round_rect(outer, radii, ring.width, &Paint::from(color));
}
