// SPDX-License-Identifier: MIT OR Apache-2.0
//! First-class PixelTarget painting helpers and reusable UI primitives for Lipos.
//!
//! These draw straight into a `PixelTarget` in physical pixels (shell surfaces
//! that are not widget trees); `App::set_scale` does not apply to them.

use crate::canvas::Color;
use crate::target::PixelTarget;
use crate::text::{FontId, Fonts};
use crate::theme::Theme;
use lipos_raster::{Bgra, Canvas, Radii, RoundRect};
pub mod icons;
pub use icons::{draw_icon, draw_icon_centered, paint_icon, LineIcon, ICON_SIZE};

pub use lipos_raster::{CONTROL_RADIUS, PANEL_RADIUS};

pub(crate) fn bgra(color: Color) -> Bgra {
    [color.b(), color.g(), color.r(), color.a()]
}

pub(crate) fn linear_canvas(surf: &mut dyn PixelTarget) -> Canvas<'_> {
    let ((width, height), stride) = (surf.size(), surf.stride());
    Canvas::new(surf.pixels_mut(), width, height, stride)
}

/// Fill a rectangle directly on a PixelTarget buffer using its native stride and bounds.
pub fn fill_rect(surf: &mut dyn PixelTarget, x: i32, y: i32, w: u32, h: u32, color: Color) {
    linear_canvas(surf).fill_rect(x, y, w, h, bgra(color));
}

/// Draw a 1-pixel rectangle outline on a PixelTarget.
pub fn stroke_rect(surf: &mut dyn PixelTarget, x: i32, y: i32, w: u32, h: u32, color: Color) {
    linear_canvas(surf).stroke_rect(x, y, w, h, bgra(color));
}

/// Fill a rectangle with rounded corners of `radius` pixels.
///
/// Corner pixels outside the curve are left untouched, so whatever was painted
/// beneath shows through without reading it back.
// reason: public drawing primitive mirroring fill_rect plus the radius.
#[allow(clippy::too_many_arguments)]
pub fn fill_round_rect(
    surf: &mut dyn PixelTarget,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    radius: u32,
    color: Color,
) {
    linear_canvas(surf).fill_round(&RoundRect::new(x, y, w, h, Radii::all(radius)), bgra(color));
}

/// Draw the 1-pixel outline of [`fill_round_rect`] with the same geometry.
// reason: public drawing primitive mirroring stroke_rect plus the radius.
#[allow(clippy::too_many_arguments)]
pub fn stroke_round_rect(
    surf: &mut dyn PixelTarget,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    radius: u32,
    color: Color,
) {
    linear_canvas(surf).stroke_round(&RoundRect::new(x, y, w, h, Radii::all(radius)), bgra(color));
}

/// Horizontal inset, in pixels, between a left-aligned label's rect and its
/// first glyph; the text is clipped to the rect, so a rect that must show a
/// label whole is this inset plus the label's measured width.
pub const LABEL_TEXT_INSET: u32 = 8;

/// Draw a text label on a PixelTarget with clipping and a font (left-aligned by default).
// reason: public drawing primitive used across app crates; its parameter list is its API.
#[allow(clippy::too_many_arguments)]
pub fn draw_label(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    text: &str,
    font: FontId,
    size: f32,
    color: Color,
) {
    draw_label_aligned(surf, fonts, x, y, w, h, text, font, size, color, false);
}

/// Draw raw text at `(x, y)` with clipping.
// reason: public drawing primitive used across app crates; its parameter list is its API.
#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    x: f32,
    y: f32,
    text: &str,
    font: FontId,
    px: f32,
    color: Color,
    clip: (i32, i32, i32, i32),
) {
    let run = fonts.shape(text, font, px);
    let size = (surf.size().0, surf.size().1, surf.stride());
    fonts.draw_run(surf.pixels_mut(), size, (x, y), &run, bgra(color), clip);
}
/// Draw a text label on a PixelTarget with optional horizontal centering.
// reason: public drawing primitive used across app crates; its parameter list is its API.
#[allow(clippy::too_many_arguments)]
pub fn draw_label_aligned(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    text: &str,
    font: FontId,
    size: f32,
    color: Color,
    center: bool,
) {
    let line_h = fonts.line_height(font, size);
    let text_y = y as f32 + (h as f32 - line_h) * 0.5;
    let text_x = if center {
        let text_w = fonts.measure(text, font, size);
        x as f32 + (w as f32 - text_w) * 0.5
    } else {
        x as f32 + LABEL_TEXT_INSET as f32
    };

    let clip = (x, y, x + w as i32, y + h as i32);
    let run = fonts.shape(text, font, size);
    let size = (surf.size().0, surf.size().1, surf.stride());
    fonts.draw_run(
        surf.pixels_mut(),
        size,
        (text_x, text_y),
        &run,
        bgra(color),
        clip,
    );
}

/// Draw standard toolkit button: rounded fill, 1px rounded border, centered label.
// reason: public drawing primitive used across app crates; its parameter list is its API.
#[allow(clippy::too_many_arguments)]
pub fn draw_button(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    text: &str,
    bg: Color,
    border: Color,
    fg: Color,
) {
    fill_round_rect(surf, x, y, w, h, CONTROL_RADIUS, bg);
    stroke_round_rect(surf, x, y, w, h, CONTROL_RADIUS, border);
    draw_label_aligned(
        surf,
        fonts,
        x,
        y,
        w,
        h,
        text,
        FontId::UI_SEMIBOLD,
        13.0,
        fg,
        true,
    );
}

/// Draw badge / chip (e.g. `[HTTPS]`, format badge `[PDF]`, or count tag).
// reason: public drawing primitive of the lipos API, kept consistent with draw_button.
#[allow(clippy::too_many_arguments)]
pub fn draw_badge(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    text: &str,
    bg: Color,
    fg: Color,
) {
    fill_round_rect(surf, x, y, w, h, CONTROL_RADIUS, bg);
    draw_label_aligned(
        surf,
        fonts,
        x,
        y,
        w,
        h,
        text,
        FontId::UI_SEMIBOLD,
        11.0,
        fg,
        true,
    );
}

// ─── Theme-aware High-Level Surface Helpers ─────────────────────────────────

/// Draw a themed panel/card container with background and border derived from `theme`.
pub fn draw_themed_panel(
    surf: &mut dyn PixelTarget,
    theme: &dyn Theme,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) {
    let radius = theme.shape().panel_radius as u32;
    fill_round_rect(surf, x, y, w, h, radius, theme.surface());
    stroke_round_rect(surf, x, y, w, h, radius, theme.border());
}

/// Draw a themed button using theme tokens (Normal / Hovered / Primary).
// reason: public drawing primitive of the lipos API, kept consistent with draw_button.
#[allow(clippy::too_many_arguments)]
pub fn draw_themed_button(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    theme: &dyn Theme,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    text: &str,
    is_hovered: bool,
    is_primary: bool,
) {
    let (bg, border, fg) = if is_primary {
        (theme.accent(), theme.accent(), Color::WHITE)
    } else if is_hovered {
        (theme.button_hovered(), theme.border(), theme.text_primary())
    } else {
        (theme.button_normal(), theme.border(), theme.text_primary())
    };

    draw_button(surf, fonts, x, y, w, h, text, bg, border, fg);
}
