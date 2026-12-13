// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lipos controls: buttons, fields and indicators.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::{ControlKind, Look, Theme};

use super::{look_panels, LiposLook};

/// Switch track.
const SWITCH: Size = Size { w: 28.0, h: 16.0 };
/// Progress track thickness.
const PROGRESS: f32 = 4.0;

impl LiposLook {
    /// A raised box: fill, 1 px border and the inner top highlight.
    pub(super) fn raised_box(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill: Color,
        edge: Color,
        lit: bool,
    ) {
        let shape = cx.theme.shape();
        let r = shape.control();
        cx.canvas.fill_round_rect(b, r, &Paint::from(fill));
        if lit && self.highlight.a() > 0 {
            let rad = shape.control_radius;
            let a = Point::new(b.x + rad, b.y + 1.5);
            let z = Point::new(b.x + b.w - rad, b.y + 1.5);
            cx.canvas.draw_line(a, z, self.highlight);
        }
        cx.canvas
            .stroke_round_rect(b, r, shape.border_width, &Paint::from(edge));
    }
}

impl Look for LiposLook {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        let theme = cx.theme;
        let (fill, edge) = if pressed {
            (theme.button_pressed(), theme.border())
        } else if hovered {
            (theme.button_hovered(), self.border_hovered)
        } else {
            (theme.button_normal(), theme.border())
        };
        self.raised_box(cx, b, fill, edge, !pressed);
        theme.text_primary()
    }

    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        let theme = cx.theme;
        let r = theme.shape().control_radius;
        if focused {
            let g = 3.0;
            let glow = Rect::new(b.x - g * 0.5, b.y - g * 0.5, b.w + g, b.h + g);
            cx.canvas.stroke_round_rect(
                glow,
                Radii::all(r + g * 0.5),
                g,
                &Paint::from(theme.accent().with_alpha(64)),
            );
            self.raised_box(cx, b, theme.input_focused_bg(), theme.accent(), false);
        } else {
            self.raised_box(cx, b, theme.input_bg(), theme.border(), false);
        }
    }

    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        let theme = cx.theme;
        let r = Radii::all(4.0);
        if checked {
            cx.canvas
                .fill_round_rect(b, r, &Paint::from(theme.accent()));
            let s = b.w;
            let w = theme.metrics().indicator_stroke;
            let p1 = Point::new(b.x + s * 0.26, b.y + s * 0.52);
            let p2 = Point::new(b.x + s * 0.43, b.y + s * 0.70);
            let p3 = Point::new(b.x + s * 0.75, b.y + s * 0.32);
            cx.canvas.stroke_line(p1, p2, w, self.on_accent);
            cx.canvas.stroke_line(p2, p3, w, self.on_accent);
        } else {
            cx.canvas.fill_round_rect(b, r, &Paint::from(self.raised));
            cx.canvas
                .stroke_round_rect(b, r, 1.0, &Paint::from(self.border_hovered));
        }
    }

    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        let theme = cx.theme;
        let d = b.w;
        let round = Radii::all(d * 0.5);
        if selected {
            cx.canvas
                .fill_round_rect(b, round, &Paint::from(theme.accent()));
            let dot = d * 0.4;
            let o = (d - dot) * 0.5;
            let inner = Rect::new(b.x + o, b.y + o, dot, dot);
            cx.canvas
                .fill_round_rect(inner, Radii::all(dot * 0.5), &Paint::from(self.on_accent));
        } else {
            cx.canvas
                .fill_round_rect(b, round, &Paint::from(self.raised));
            cx.canvas
                .stroke_round_rect(b, round, 1.0, &Paint::from(self.border_hovered));
        }
    }

    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        SWITCH
    }

    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
        look_panels::switch(self, cx, track, on);
    }

    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        filled: Rect,
        thumb: Point,
        dragging: bool,
    ) {
        look_panels::slider(self, cx, track, filled, thumb, dragging);
    }

    fn progress_thickness(&self, _theme: &dyn Theme) -> f32 {
        PROGRESS
    }

    fn progress(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill: Rect,
        track: Color,
        fill_color: Color,
    ) {
        let r = Radii::all(b.h.min(b.w) * 0.5);
        cx.canvas.fill_round_rect(b, r, &Paint::from(track));
        if fill.w > 0.0 && fill.h > 0.0 {
            cx.canvas.fill_round_rect(fill, r, &Paint::from(fill_color));
        }
    }

    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        look_panels::dropdown(self, cx, b, hovered)
    }
    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        look_panels::popup(self, cx, b);
    }
    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        look_panels::popup_row(self, cx, row, hovered, selected)
    }
    fn scrollbar(&self, cx: &mut RenderCtx<'_>, _track: Option<Rect>, thumb: Rect) {
        let r = Radii::all(thumb.w.min(thumb.h) * 0.5);
        cx.canvas
            .fill_round_rect(thumb, r, &Paint::from(self.thumb));
    }
    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        look_panels::tab(self, cx, tab, bar, selected)
    }
    fn tab_bar(&self, cx: &mut RenderCtx<'_>, bar: Rect) {
        let rule = Rect::new(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0);
        cx.canvas.fill_rect(rule, cx.theme.divider());
    }
    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, _kind: ControlKind) {
        let theme = cx.theme;
        let ring = theme.focus_ring();
        let o = ring.offset;
        let r = Radii::all(theme.shape().control_radius + o);
        let b = Rect::new(b.x - o, b.y - o, b.w + o * 2.0, b.h + o * 2.0);
        cx.canvas.stroke_round_rect(
            b,
            r,
            ring.width,
            &Paint::from(theme.accent().with_alpha(178)),
        );
    }
}
