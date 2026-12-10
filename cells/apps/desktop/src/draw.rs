// SPDX-License-Identifier: MIT
//! Drawing primitives for CellOS Desktop, delegated to standard Lipos surface painting.

pub use lipos::canvas::Color;
pub use lipos::surface::{
    draw_button, draw_icon_centered, draw_text, fill_rect, fill_round_rect, stroke_round_rect,
    LineIcon, CONTROL_RADIUS, PANEL_RADIUS,
};
pub use lipos::theme::Theme;

// reason: thin rendering wrapper mirroring `draw_label_aligned`, called from many sites.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_label(
    surf: &mut lipos_cellos::Surface,
    fonts: &mut lipos_text::typography::TextFonts,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    text: &str,
    face: lipos_text::typography::FontFace,
    size: f32,
    color: Color,
    center: bool,
) {
    lipos::surface::draw_label_aligned(surf, fonts, x, y, w, h, text, face, size, color, center);
}
