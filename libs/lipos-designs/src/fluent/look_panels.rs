// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fluent's drop-down, popups, scroll bars, tabs and focus ring.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::Elevation;

use super::look::fill;
use super::FluentLook;

/// The selected tab's bar.
const TAB_BAR: Size = Size { w: 16.0, h: 3.0 };

/// A button-like field with a chevron on the right.
pub(super) fn dropdown(look: &FluentLook, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
    let theme = cx.theme;
    let bg = if hovered {
        theme.button_hovered()
    } else {
        theme.button_normal()
    };
    look.control(cx, b, bg, false);
    let c = Point::new(b.x + b.w - 16.0, b.y + b.h * 0.5);
    let ink = theme.text_secondary();
    let left = Point::new(c.x - 4.0, c.y - 2.0);
    let tip = Point::new(c.x, c.y + 2.0);
    let right = Point::new(c.x + 4.0, c.y - 2.0);
    cx.canvas.stroke_line(left, tip, 1.2, ink);
    cx.canvas.stroke_line(tip, right, 1.2, ink);
    theme.text_primary()
}

/// The surface with the panel radius, a soft shadow and a hairline edge.
pub(super) fn popup(cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let shape = theme.shape();
    if let Some(shadow) = theme.elevation(Elevation::Popup) {
        cx.canvas.draw_shadow(b, shape.panel(), &shadow);
    }
    cx.canvas
        .fill_round_rect(b, shape.panel(), &Paint::from(theme.surface()));
    let edge = Paint::from(theme.border());
    cx.canvas.stroke_round_rect(b, shape.panel(), 1.0, &edge);
}

/// Inset rows with a subtle fill; the selected one has an accent pill.
pub(super) fn popup_row(
    look: &FluentLook,
    cx: &mut RenderCtx<'_>,
    row: Rect,
    hovered: bool,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    let r = theme.shape().control_radius;
    let inner = Rect::new(row.x + 2.0, row.y + 1.0, row.w - 4.0, row.h - 2.0);
    if selected {
        fill(cx, inner, r, look.subtle_selected);
        let pill = Rect::new(inner.x, inner.y + inner.h * 0.5 - 8.0, 3.0, 16.0);
        fill(cx, pill, 1.5, theme.accent());
    } else if hovered {
        fill(cx, inner, r, look.subtle);
    }
    theme.text_primary()
}

/// A thin rounded thumb, no track.
pub(super) fn scrollbar(cx: &mut RenderCtx<'_>, _track: Option<Rect>, thumb: Rect) {
    let theme = cx.theme;
    let (w, h) = (thumb.w.min(4.0), thumb.h.min(4.0));
    let t = if thumb.h >= thumb.w {
        Rect::new(thumb.x + (thumb.w - w) * 0.5, thumb.y, w, thumb.h)
    } else {
        Rect::new(thumb.x, thumb.y + (thumb.h - h) * 0.5, thumb.w, h)
    };
    let r = t.w.min(t.h) * 0.5;
    fill(cx, t, r, theme.text_secondary().with_alpha(160));
}

/// The selected title in the text colour over a short centred accent bar.
pub(super) fn tab(cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
    let theme = cx.theme;
    if selected {
        let x = tab.x + (tab.w - TAB_BAR.w) * 0.5;
        let y = bar.y + bar.h - TAB_BAR.h - 1.0;
        let pill = Rect::new(x, y, TAB_BAR.w, TAB_BAR.h);
        fill(cx, pill, TAB_BAR.h * 0.5, theme.accent());
        theme.text_primary()
    } else {
        theme.text_secondary()
    }
}

/// A very faint rule along the bottom.
pub(super) fn tab_bar(cx: &mut RenderCtx<'_>, bar: Rect) {
    let rule = Rect::new(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0);
    cx.canvas.fill_rect(rule, cx.theme.divider());
}

/// The double ring: the token's outer ring around a 1 px bg line.
pub(super) fn focus_ring(cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let ring = theme.focus_ring();
    let base = if ring.follows_shape {
        theme.shape().control_radius
    } else {
        0.0
    };
    let grow = |o: f32| Rect::new(b.x - o, b.y - o, b.w + o * 2.0, b.h + o * 2.0);
    let o = ring.offset;
    let inner = Paint::from(theme.bg());
    cx.canvas.stroke_round_rect(
        grow(o - ring.width + 1.0),
        Radii::all(base + o - 1.0),
        1.0,
        &inner,
    );
    let outer = Paint::from(ring.color);
    cx.canvas
        .stroke_round_rect(grow(o), Radii::all(base + o), ring.width, &outer);
}
