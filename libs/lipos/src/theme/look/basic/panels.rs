// SPDX-License-Identifier: MIT OR Apache-2.0
//! The basic look of fields with a list, popups, scroll bars, tabs and the
//! focus ring.

use crate::canvas::{Color, Paint, Radii};
use crate::layout::{Point, Rect};
use crate::node::RenderCtx;
use crate::theme::{draw_elevation, Elevation};

use super::control_box;

/// The scroll thumb's opacity over the secondary text colour.
const THUMB_ALPHA: u8 = 140;
/// The selected tab's underline.
const UNDERLINE: f32 = 2.0;

/// [`Look::dropdown`](super::super::Look::dropdown): a button-coloured box with a "v" arrow.
pub fn dropdown(cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
    let theme = cx.theme;
    let bg = if hovered {
        theme.button_hovered()
    } else {
        theme.button_normal()
    };
    control_box(cx, b, bg, theme.border());
    let y = b.y + (b.h - cx.line_height()) * 0.5;
    cx.draw_text(Point::new(b.x + b.w - 18.0, y), "v", theme.text_secondary());
    theme.text_primary()
}

/// [`Look::popup`](super::super::Look::popup): the surface colour, panel radius, popup shadow.
pub fn popup(cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let shape = theme.shape();
    draw_elevation(cx, Elevation::Popup, b, shape.panel());
    cx.canvas
        .fill_round_rect(b, shape.panel(), &Paint::from(theme.surface()));
    cx.canvas.stroke_round_rect(
        b,
        shape.panel(),
        shape.border_width,
        &Paint::from(theme.border()),
    );
}

/// [`Look::popup_row`](super::super::Look::popup_row): hover and selection highlights.
pub fn popup_row(cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
    let theme = cx.theme;
    let radii = theme.shape().control();
    if hovered {
        cx.canvas
            .fill_round_rect(row, radii, &Paint::from(theme.button_hovered()));
        theme.text_primary()
    } else if selected {
        cx.canvas
            .fill_round_rect(row, radii, &Paint::from(theme.list_selected_bg()));
        theme.list_selected_fg()
    } else {
        theme.text_primary()
    }
}

/// [`Look::scrollbar`](super::super::Look::scrollbar): a surface track and a translucent thumb.
pub fn scrollbar(cx: &mut RenderCtx<'_>, track: Option<Rect>, thumb: Rect) {
    let theme = cx.theme;
    if let Some(track) = track {
        cx.canvas.fill_rect(track, theme.surface());
    }
    cx.canvas
        .fill_rect(thumb, theme.text_secondary().with_alpha(THUMB_ALPHA));
}

/// [`Look::tab`](super::super::Look::tab): an accent underline under the selected tab.
pub fn tab(cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
    let theme = cx.theme;
    if selected {
        let underline = Rect::new(tab.x, bar.y + bar.h - UNDERLINE, tab.w, UNDERLINE);
        cx.canvas
            .fill_round_rect(underline, Radii::ZERO, &Paint::from(theme.accent()));
        theme.text_primary()
    } else {
        theme.text_secondary()
    }
}

/// [`Look::tab_bar`](super::super::Look::tab_bar): a divider rule along the bottom.
pub fn tab_bar(cx: &mut RenderCtx<'_>, bar: Rect) {
    let rule = Rect::new(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0);
    cx.canvas.fill_rect(rule, cx.theme.divider());
}

/// [`Look::focus_ring`](super::super::Look::focus_ring): the theme's `FocusRing` token.
pub fn focus_ring(cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let ring = theme.focus_ring();
    let radii = if ring.follows_shape {
        Radii::all((theme.shape().control_radius + ring.offset).max(0.0))
    } else {
        Radii::ZERO
    };
    let o = ring.offset;
    let b = Rect::new(b.x - o, b.y - o, b.w + o * 2.0, b.h + o * 2.0);
    cx.canvas
        .stroke_round_rect(b, radii, ring.width, &Paint::from(ring.color));
}
