// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cupertino's [`Look`]: push buttons, fields, progress bars and scroll bars
//! here; marks in `look_marks`, panels in `look_panels`.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::{ControlKind, Look, Theme};

use super::{look_marks as marks, look_panels as panels, CupertinoLook};

/// A switch's track: a 38×22 pill.
const SWITCH: Size = Size { w: 38.0, h: 22.0 };
/// A progress bar's thickness.
const PROGRESS: f32 = 6.0;

/// A raised control: soft shadow, `fill` and a hairline edge.
pub(super) fn raised(
    cx: &mut RenderCtx<'_>,
    shadow: &CupertinoLook,
    b: Rect,
    radii: Radii,
    fill: Color,
) {
    let theme = cx.theme;
    cx.canvas.draw_shadow(b, radii, &shadow.control_shadow);
    cx.canvas.fill_round_rect(b, radii, &Paint::from(fill));
    let edge = theme.shape().border_width;
    cx.canvas
        .stroke_round_rect(b, radii, edge, &Paint::from(theme.border()));
}

/// The button fill for a state.
pub(super) fn button_fill(theme: &dyn Theme, hovered: bool, pressed: bool) -> Color {
    if pressed {
        theme.button_pressed()
    } else if hovered {
        theme.button_hovered()
    } else {
        theme.button_normal()
    }
}

impl Look for CupertinoLook {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        let theme = cx.theme;
        let fill = button_fill(theme, hovered, pressed);
        raised(cx, self, b, theme.shape().control(), fill);
        theme.text_primary()
    }

    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        // The focus glow around it is the focus ring's.
        let theme = cx.theme;
        let (bg, edge) = if focused {
            (theme.input_focused_bg(), theme.input_focused_border())
        } else {
            (theme.input_bg(), theme.border())
        };
        let radii = theme.shape().control();
        cx.canvas.fill_round_rect(b, radii, &Paint::from(bg));
        let width = theme.shape().border_width;
        cx.canvas
            .stroke_round_rect(b, radii, width, &Paint::from(edge));
    }

    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        marks::check_box(self, cx, b, checked);
    }

    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        marks::radio(self, cx, b, selected);
    }

    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        SWITCH
    }

    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
        marks::switch(self, cx, track, on);
    }

    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        filled: Rect,
        thumb: Point,
        dragging: bool,
    ) {
        marks::slider(self, cx, (track, filled), thumb, dragging);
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
        let round = Radii::all(b.h.min(b.w) * 0.5);
        cx.canvas.fill_round_rect(b, round, &Paint::from(track));
        if fill.w <= 0.0 || fill.h <= 0.0 {
            return;
        }
        if fill.w >= fill.h {
            cx.canvas
                .fill_round_rect(fill, round, &Paint::from(fill_color));
        } else {
            // Shorter than its rounded end: the track's end clips it.
            cx.canvas.push_clip(b, round);
            cx.canvas.fill_rect(fill, fill_color);
            cx.canvas.pop_clip();
        }
    }

    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        panels::dropdown(self, cx, b, hovered)
    }

    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        panels::popup(cx, b);
    }

    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        panels::popup_row(cx, row, hovered, selected)
    }

    fn scrollbar(&self, cx: &mut RenderCtx<'_>, _track: Option<Rect>, thumb: Rect) {
        // Overlay style: no track, a thin rounded thumb.
        let round = Radii::all(thumb.w.min(thumb.h) * 0.5);
        cx.canvas
            .fill_round_rect(thumb, round, &Paint::from(self.scroll_thumb));
    }

    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        panels::tab(self, cx, tab, bar, selected)
    }

    fn tab_bar(&self, _cx: &mut RenderCtx<'_>, _bar: Rect) {
        // The segments are the whole bar.
    }

    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, _kind: ControlKind) {
        panels::focus_ring(self, cx, b);
    }
}
