// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fluent's controls: buttons, fields and marks.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::{ControlKind, Look, Theme};

use super::{look_panels as panels, FluentLook};
use crate::skin::{mix, on};

/// The switch track.
const SWITCH: Size = Size { w: 40.0, h: 20.0 };

/// Fill `r` with rounded corners `radius`.
pub(super) fn fill(cx: &mut RenderCtx<'_>, r: Rect, radius: f32, color: Color) {
    cx.canvas
        .fill_round_rect(r, Radii::all(radius), &Paint::from(color));
}

/// A circle of diameter `d` centred on `c`.
fn dot(cx: &mut RenderCtx<'_>, c: Point, d: f32, color: Color) {
    let r = d * 0.5;
    fill(cx, Rect::new(c.x - r, c.y - r, d, d), r, color);
}

impl FluentLook {
    /// A control fill inside a 1 px border whose bottom edge is darker.
    pub(super) fn control(&self, cx: &mut RenderCtx<'_>, b: Rect, bg: Color, flat: bool) {
        let r = cx.theme.shape().control_radius;
        let border = cx.theme.border();
        fill(cx, b, r, if flat { border } else { self.edge_bottom });
        fill(cx, Rect::new(b.x, b.y, b.w, b.h - 1.0), r, border);
        fill(
            cx,
            Rect::new(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0),
            r - 1.0,
            bg,
        );
    }
}

impl Look for FluentLook {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        let theme = cx.theme;
        let bg = if pressed {
            theme.button_pressed()
        } else if hovered {
            theme.button_hovered()
        } else {
            theme.button_normal()
        };
        self.control(cx, b, bg, pressed);
        if pressed {
            theme.text_secondary()
        } else {
            theme.text_primary()
        }
    }

    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        let theme = cx.theme;
        let bg = if focused {
            theme.input_focused_bg()
        } else {
            theme.input_bg()
        };
        self.control(cx, b, bg, true);
        let (h, color) = if focused {
            (2.0, theme.input_focused_border())
        } else {
            (1.0, theme.text_secondary())
        };
        let r = theme.shape().control_radius;
        cx.canvas.push_clip(b, Radii::all(r));
        cx.canvas
            .fill_rect(Rect::new(b.x, b.y + b.h - h, b.w, h), color);
        cx.canvas.pop_clip();
    }

    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        let theme = cx.theme;
        let r = theme.shape().control_radius;
        if checked {
            let accent = theme.accent();
            fill(cx, b, r, accent);
            let s = b.w;
            let ink = on(accent);
            let start = Point::new(b.x + s * 0.27, b.y + s * 0.52);
            let mid = Point::new(b.x + s * 0.43, b.y + s * 0.68);
            let end = Point::new(b.x + s * 0.74, b.y + s * 0.34);
            cx.canvas.stroke_line(start, mid, 2.0, ink);
            cx.canvas.stroke_line(mid, end, 2.0, ink);
        } else {
            fill(cx, b, r, self.subtle);
            let stroke = theme.metrics().indicator_stroke;
            let edge = Paint::from(theme.text_secondary());
            cx.canvas.stroke_round_rect(b, Radii::all(r), stroke, &edge);
        }
    }

    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        let theme = cx.theme;
        let d = b.w;
        let c = Point::new(b.x + d * 0.5, b.y + d * 0.5);
        if selected {
            let accent = theme.accent();
            dot(cx, c, d, accent);
            dot(cx, c, d * 0.5, on(accent));
        } else {
            dot(cx, c, d, self.subtle);
            let stroke = theme.metrics().indicator_stroke;
            let edge = Paint::from(theme.text_secondary());
            cx.canvas
                .stroke_round_rect(b, Radii::all(d * 0.5), stroke, &edge);
        }
    }

    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        SWITCH
    }

    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on_: bool) {
        let theme = cx.theme;
        let half = track.h * 0.5;
        let knob = track.h - 8.0;
        let cy = track.y + half;
        if on_ {
            let accent = theme.accent();
            fill(cx, track, half, accent);
            dot(
                cx,
                Point::new(track.x + track.w - half, cy),
                knob,
                on(accent),
            );
        } else {
            fill(cx, track, half, self.subtle);
            let edge = Paint::from(theme.text_secondary());
            cx.canvas
                .stroke_round_rect(track, Radii::all(half), 1.0, &edge);
            let secondary = theme.text_secondary();
            dot(cx, Point::new(track.x + half, cy), knob, secondary);
        }
    }

    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        filled: Rect,
        thumb: Point,
        dragging: bool,
    ) {
        let theme = cx.theme;
        let t = theme.metrics().track_thickness;
        let line = |r: Rect| Rect::new(r.x, r.y + (r.h - t) * 0.5, r.w, t);
        fill(cx, line(track), t * 0.5, theme.slider_track());
        if filled.w > 0.0 {
            fill(cx, line(filled), t * 0.5, theme.accent());
        }
        let d = theme.metrics().thumb_radius * 2.0;
        dot(
            cx,
            thumb,
            d,
            mix(self.edge_bottom, theme.text_secondary(), 0.25),
        );
        dot(cx, thumb, d - 2.0, theme.surface());
        dot(
            cx,
            thumb,
            if dragging { d * 0.6 } else { d * 0.42 },
            theme.accent(),
        );
    }

    fn progress_thickness(&self, _theme: &dyn Theme) -> f32 {
        4.0
    }

    fn progress(&self, cx: &mut RenderCtx<'_>, b: Rect, f: Rect, track: Color, fill_color: Color) {
        let r = b.h * 0.5;
        let thin = Rect::new(b.x, b.y + r - 0.5, b.w, 1.0);
        fill(cx, thin, 0.5, track);
        if f.w > 0.0 {
            fill(cx, f, r, fill_color);
        }
    }

    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        panels::dropdown(self, cx, b, hovered)
    }

    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        panels::popup(cx, b);
    }

    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        panels::popup_row(self, cx, row, hovered, selected)
    }

    fn scrollbar(&self, cx: &mut RenderCtx<'_>, track: Option<Rect>, thumb: Rect) {
        panels::scrollbar(cx, track, thumb);
    }

    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        panels::tab(cx, tab, bar, selected)
    }

    fn tab_bar(&self, cx: &mut RenderCtx<'_>, bar: Rect) {
        panels::tab_bar(cx, bar);
    }

    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, _kind: ControlKind) {
        panels::focus_ring(cx, b);
    }
}
