// SPDX-License-Identifier: MIT OR Apache-2.0
//! Material drop-downs, menus, scroll bars, tabs and the focus ring.

use lipos::layout::Rect;
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::{ControlKind, Elevation};

/// The drop-down arrow: a filled triangle this wide, half as tall.
const ARROW: f32 = 10.0;
/// From the field's right edge to the arrow's centre (a 24 px icon 12 px in).
const ARROW_INSET: f32 = 24.0;
/// The scroll thumb's opacity over on-surface-variant.
const THUMB_ALPHA: u8 = 110;
/// The selected tab's indicator thickness.
const INDICATOR: f32 = 3.0;
/// The tab bar's padding around each title: the indicator spans the title.
const TAB_PAD: f32 = 12.0;
/// The shortest tab indicator.
const INDICATOR_MIN: f32 = 24.0;

/// An outlined field (1 px outline, on-surface when hovered) with a filled
/// on-surface-variant triangle.
pub(super) fn dropdown(cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
    let theme = cx.theme;
    let shape = theme.shape();
    let edge = if hovered {
        theme.text_primary()
    } else {
        theme.border()
    };
    cx.canvas
        .stroke_round_rect(b, shape.control(), shape.border_width, &Paint::from(edge));
    // One 1 px row per step, each 2 px narrower than the one above.
    let rows = (ARROW * 0.5) as u32;
    let x = (b.x + b.w - ARROW_INSET - ARROW * 0.5 + 0.5) as i32 as f32;
    let y = (b.y + (b.h - ARROW * 0.5) * 0.5 + 0.5) as i32 as f32;
    let color = theme.text_secondary();
    for i in 0..rows {
        let i = i as f32;
        let row = Rect::new(x + i, y + i, ARROW - i * 2.0, 1.0);
        cx.canvas.fill_rect(row, color);
    }
    theme.text_primary()
}

/// A surface-container panel with 4 px corners at elevation 2, no edge.
pub(super) fn popup(cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let radii = theme.shape().panel();
    if let Some(shadow) = theme.elevation(Elevation::Popup) {
        cx.canvas.draw_shadow(b, radii, &shadow);
    }
    cx.canvas
        .fill_round_rect(b, radii, &Paint::from(theme.surface()));
}

/// Menu items: the selected one on secondary container, an on-surface
/// state layer under the pointer.
pub(super) fn popup_row(cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
    let theme = cx.theme;
    let mut text = theme.text_primary();
    if selected {
        cx.canvas.fill_rect(row, theme.list_selected_bg());
        text = theme.list_selected_fg();
    }
    if hovered {
        let layer = theme.text_primary().with_alpha(theme.state_layer().hover);
        cx.canvas
            .fill_round_rect(row, Radii::ZERO, &Paint::from(layer));
    }
    text
}

/// A thin rounded thumb of translucent on-surface-variant, no track.
pub(super) fn scrollbar(cx: &mut RenderCtx<'_>, _track: Option<Rect>, thumb: Rect) {
    let theme = cx.theme;
    let round = Radii::all(thumb.w.min(thumb.h) * 0.5);
    let color = theme.text_secondary().with_alpha(THUMB_ALPHA);
    cx.canvas.fill_round_rect(thumb, round, &Paint::from(color));
}

/// A primary tab: the selected one has an accent title and a 3 px accent
/// indicator, rounded on top, under its title; the others on-surface-variant.
pub(super) fn tab(cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
    let theme = cx.theme;
    if !selected {
        return theme.text_secondary();
    }
    let accent = theme.accent();
    let w = (tab.w - TAB_PAD * 2.0).max(INDICATOR_MIN.min(tab.w));
    let x = tab.x + (tab.w - w) * 0.5;
    // It rests on the bar's 1 px divider, which `tab_bar` paints afterwards.
    let line = Rect::new(x, bar.y + bar.h - 1.0 - INDICATOR, w, INDICATOR);
    let top = Radii {
        top_left: INDICATOR,
        top_right: INDICATOR,
        bottom_right: 0.0,
        bottom_left: 0.0,
    };
    cx.canvas.fill_round_rect(line, top, &Paint::from(accent));
    accent
}

/// A 1 px outline-variant divider along the bar's bottom.
pub(super) fn tab_bar(cx: &mut RenderCtx<'_>, bar: Rect) {
    let rule = Rect::new(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0);
    cx.canvas.fill_rect(rule, cx.theme.divider());
}

/// The theme's ring. Following the shape, it is a pill around buttons and
/// rounds everything else with the control radius.
pub(super) fn focus_ring(cx: &mut RenderCtx<'_>, b: Rect, kind: ControlKind) {
    let theme = cx.theme;
    let ring = theme.focus_ring();
    // The stroke runs inside its rectangle: grow by gap and width so the
    // ring sits wholly `offset` outside the widget.
    let o = ring.offset + ring.width;
    let pill = kind == ControlKind::Button;
    let b = Rect::new(b.x - o, b.y - o, b.w + o * 2.0, b.h + o * 2.0);
    let radii = match (ring.follows_shape, pill) {
        (false, _) => Radii::ZERO,
        (true, true) => Radii::all(b.w.min(b.h) * 0.5),
        (true, false) => Radii::all(theme.shape().control_radius + o),
    };
    cx.canvas
        .stroke_round_rect(b, radii, ring.width, &Paint::from(ring.color));
}
