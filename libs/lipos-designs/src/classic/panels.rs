// SPDX-License-Identifier: MIT OR Apache-2.0
//! The classic drop-down field, scroll bar and tabs.

use lipos::layout::Rect;
use lipos::node::RenderCtx;
use lipos::render::Color;

use super::bevel::{fill, frame, inset, px, raised, snap, sunken};
use super::ClassicLook;

/// A white well with a raised square button at its right holding a small
/// solid triangle.
pub(super) fn dropdown(
    look: &ClassicLook,
    cx: &mut RenderCtx<'_>,
    b: Rect,
    hovered: bool,
) -> Color {
    let theme = cx.theme;
    let b = snap(b);
    sunken(cx, look, b, theme.input_bg());
    let side = (b.h - 4.0)
        .min(theme.metrics().scrollbar_width + 1.0)
        .max(0.0);
    let button = Rect::new(b.x + b.w - 2.0 - side, b.y + 2.0, side, b.h - 4.0);
    let face = if hovered {
        theme.button_hovered()
    } else {
        theme.button_normal()
    };
    raised(cx, look, button, face);
    // Inside a white well the outer top-left edge is the light shade, not
    // white, so the button does not melt into the field.
    let button = snap(button);
    frame(cx, button, look.light, look.dark_shadow);
    frame(cx, inset(button, 1.0), look.highlight, look.shadow);
    // The triangle: rows 7, 5, 3 and 1 px wide.
    let (x0, y0) = (
        px(button.x + (button.w - 7.0) * 0.5),
        px(button.y + (button.h - 4.0) * 0.5),
    );
    let ink = theme.text_primary();
    for row in 0..4 {
        let i = row as f32;
        fill(cx, x0 + i, y0 + i, 7.0 - 2.0 * i, 1.0, ink);
    }
    theme.text_primary()
}

/// A pale track and a raised thumb as wide as the bar.
pub(super) fn scrollbar(
    look: &ClassicLook,
    cx: &mut RenderCtx<'_>,
    track: Option<Rect>,
    thumb: Rect,
) {
    let face = cx.theme.button_normal();
    let thumb = match track {
        Some(track) => {
            let track = snap(track);
            cx.canvas.fill_rect(track, look.trough);
            if track.h >= track.w {
                Rect::new(track.x, thumb.y, track.w, thumb.h)
            } else {
                Rect::new(thumb.x, track.y, thumb.w, track.h)
            }
        }
        // No track: the widget insets the thumb 1 px across the bar.
        None if thumb.w >= thumb.h => Rect::new(thumb.x, thumb.y - 1.0, thumb.w, thumb.h + 2.0),
        None => Rect::new(thumb.x - 1.0, thumb.y, thumb.w + 2.0, thumb.h),
    };
    raised(cx, look, thumb, face);
}

/// A raised tab standing on the page's top edge; the selected one is 2 px
/// taller and open at the bottom, joined to the page.
pub(super) fn tab(
    look: &ClassicLook,
    cx: &mut RenderCtx<'_>,
    tab: Rect,
    bar: Rect,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    let (t, b) = (snap(tab), snap(bar));
    let bottom = b.y + b.h;
    // The page's raised top edge, two rows at the bar's foot: under this tab
    // unless selected, and on to the bar's end (later tabs paint over it).
    let edge = bottom - 2.0;
    let from = if selected { t.x + t.w } else { t.x };
    fill(cx, from, edge, b.x + b.w - from, 1.0, look.highlight);
    fill(cx, from, edge + 1.0, b.x + b.w - from, 1.0, look.light);
    let (top, foot) = if selected {
        (b.y, bottom)
    } else {
        (b.y + 2.0, edge)
    };
    let (x, x1, h) = (t.x, t.x + t.w - 1.0, foot - top);
    // Face, then the bevel with 1 px cut corners: light top-left, dark right.
    let face = theme.button_normal();
    fill(cx, x, top + 2.0, t.w, h - 2.0, face);
    fill(cx, x + 2.0, top + 1.0, t.w - 4.0, 1.0, face);
    fill(cx, x + 2.0, top, t.w - 4.0, 1.0, look.highlight);
    fill(cx, x + 1.0, top + 1.0, 1.0, 1.0, look.highlight);
    fill(cx, x, top + 2.0, 1.0, h - 2.0, look.highlight);
    fill(cx, x + 1.0, top + 2.0, 1.0, h - 2.0, look.light);
    fill(cx, x1, top + 2.0, 1.0, h - 2.0, look.dark_shadow);
    fill(cx, x1 - 1.0, top + 1.0, 1.0, 1.0, look.dark_shadow);
    fill(cx, x1 - 1.0, top + 2.0, 1.0, h - 2.0, look.shadow);
    theme.text_primary()
}
