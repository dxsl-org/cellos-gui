// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`ClassicLook`]'s buttons, fields, indicators, slider and progress bar;
//! the list, popup, scroll bar, tab and focus parts are in `panels`.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::{ControlKind, Look, Theme};

use super::bevel::{fill, inset, px, raised, snap, sunken};
use super::{panels, ClassicLook};

/// A switch's trough: room for a 14 px knob and its travel.
const SWITCH: Size = Size { w: 34.0, h: 18.0 };
/// A progress bar's thickness.
const PROGRESS: f32 = 18.0;
/// A progress block's length and the gap after it.
const BLOCK: f32 = 8.0;
const BLOCK_GAP: f32 = 2.0;
/// The check mark: the top row of each 3 px column of a 7×7 glyph.
const CHECK: [f32; 7] = [2.0, 3.0, 4.0, 3.0, 2.0, 1.0, 0.0];

impl Look for ClassicLook {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        let theme = cx.theme;
        if pressed {
            sunken(cx, self, b, theme.button_pressed());
        } else {
            let face = if hovered {
                theme.button_hovered()
            } else {
                theme.button_normal()
            };
            raised(cx, self, b, face);
        }
        theme.text_primary()
    }

    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        let theme = cx.theme;
        let well = if focused {
            theme.input_focused_bg()
        } else {
            theme.input_bg()
        };
        sunken(cx, self, b, well);
    }

    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        let theme = cx.theme;
        let b = snap(b);
        sunken(cx, self, b, theme.input_bg());
        if checked {
            // The pixel check: seven 3 px columns stepping down then up.
            let (x0, y0) = (px(b.x + (b.w - 7.0) * 0.5), px(b.y + (b.h - 7.0) * 0.5));
            let ink = theme.text_primary();
            for (i, top) in CHECK.iter().enumerate() {
                fill(cx, x0 + i as f32, y0 + top, 1.0, 3.0, ink);
            }
        }
    }

    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        let theme = cx.theme;
        let b = snap(b);
        let d = b.w;
        // Stacked discs, each nudged to the top-left of the last, leave a
        // shadow crescent on the top-left and a light one on the bottom-right.
        for (off, size, color) in [
            (0.0, d, self.highlight),
            (0.0, d - 1.0, self.shadow),
            (1.0, d - 2.0, self.light),
            (1.0, d - 3.0, self.dark_shadow),
            (2.0, d - 4.0, theme.input_bg()),
        ] {
            disc(cx, Rect::new(b.x + off, b.y + off, size, size), color);
        }
        if selected {
            let dot = px(d * 0.4);
            let at = px((d - dot) * 0.5);
            disc(
                cx,
                Rect::new(b.x + at, b.y + at, dot, dot),
                theme.text_primary(),
            );
        }
    }

    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        SWITCH
    }

    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
        let track = snap(track);
        let well = if on { cx.theme.accent() } else { self.trough };
        sunken(cx, self, track, well);
        let side = track.h - 4.0;
        let x = if on {
            track.x + track.w - 2.0 - side
        } else {
            track.x + 2.0
        };
        let face = cx.theme.button_normal();
        raised(cx, self, Rect::new(x, track.y + 2.0, side, side), face);
    }

    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        _filled: Rect,
        thumb: Point,
        _dragging: bool,
    ) {
        let theme = cx.theme;
        // A 4 px groove: the sunken bevel alone, no fill.
        sunken(cx, self, track, theme.bg());
        // An 11×21 raised block across the groove (21×11 on a vertical one).
        let r = theme.metrics().thumb_radius;
        let (half_along, half_across) = (r + 0.5, 2.0 * r + 0.5);
        let (hw, hh) = if track.h > track.w {
            (half_across, half_along)
        } else {
            (half_along, half_across)
        };
        let block = Rect::new(px(thumb.x - hw), px(thumb.y - hh), 2.0 * hw, 2.0 * hh);
        raised(cx, self, block, theme.button_normal());
    }

    fn progress_thickness(&self, _theme: &dyn Theme) -> f32 {
        PROGRESS
    }

    fn progress(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill_r: Rect,
        track: Color,
        fill_color: Color,
    ) {
        let b = snap(b);
        // A thin sunken box (1 px edge) with a 1 px margin around the blocks.
        fill(cx, b.x, b.y, b.w, b.h, track);
        super::bevel::frame(cx, b, self.shadow, self.highlight);
        let room = inset(b, 2.0);
        if room.w <= 0.0 || room.h <= 0.0 || fill_r.w <= 0.0 || fill_r.h <= 0.0 {
            return;
        }
        if b.h > b.w {
            // Vertical: blocks stack up from the bottom.
            let top = fill_r.y;
            let mut y = room.y + room.h;
            while y > room.y && y > top {
                let h = BLOCK.min(y - room.y);
                fill(cx, room.x, y - h, room.w, h, fill_color);
                y -= BLOCK + BLOCK_GAP;
            }
        } else {
            let end = fill_r.x + fill_r.w;
            let mut x = room.x;
            while x < room.x + room.w && x < end {
                let w = BLOCK.min(room.x + room.w - x);
                fill(cx, x, room.y, w, room.h, fill_color);
                x += BLOCK + BLOCK_GAP;
            }
        }
    }

    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        panels::dropdown(self, cx, b, hovered)
    }

    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        raised(cx, self, b, cx.theme.surface());
    }

    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        let theme = cx.theme;
        if hovered || selected {
            cx.canvas.fill_rect(snap(row), theme.list_selected_bg());
            theme.list_selected_fg()
        } else {
            theme.text_primary()
        }
    }

    fn scrollbar(&self, cx: &mut RenderCtx<'_>, track: Option<Rect>, thumb: Rect) {
        panels::scrollbar(self, cx, track, thumb);
    }

    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        panels::tab(self, cx, tab, bar, selected)
    }

    /// Nothing: each tab draws the page's raised top edge beside and under
    /// itself, so the selected tab can join the page (tabs paint first).
    fn tab_bar(&self, _cx: &mut RenderCtx<'_>, _bar: Rect) {}

    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, _kind: ControlKind) {
        let ring = cx.theme.focus_ring();
        let o = ring.offset;
        let r = Rect::new(b.x - o, b.y - o, b.w + 2.0 * o, b.h + 2.0 * o);
        super::bevel::dotted(cx, r, ring.color);
    }
}

/// A filled circle in `r` (square).
fn disc(cx: &mut RenderCtx<'_>, r: Rect, color: Color) {
    if r.w > 0.0 {
        cx.canvas
            .fill_round_rect(r, Radii::all(r.w * 0.5), &Paint::from(color));
    }
}
