// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared theme-derived colour helpers for the v2 node widgets.

use crate::canvas::Color;
use crate::theme::Theme;

/// Readable text colour for content drawn on `fill` (e.g. an accent button).
///
/// Picks the lighter of the theme's `bg`/`text_primary` pair for dark fills
/// and the darker one for light fills, using perceived (YIQ) brightness.
pub(crate) fn text_on(theme: &dyn Theme, fill: Color) -> Color {
    let (a, b) = (theme.bg(), theme.text_primary());
    let (light, dark) = if brightness(a) >= brightness(b) {
        (a, b)
    } else {
        (b, a)
    };
    if brightness(fill) >= 150 {
        dark
    } else {
        light
    }
}

/// `tint` strength for a hovered filled control.
pub(crate) const HOVER_TINT: u8 = 36;
/// `tint` strength for a pressed filled control.
pub(crate) const PRESSED_TINT: u8 = 72;

/// Hover/pressed state of a filled control: tint `fill` towards the theme's
/// text colour (lightens on dark themes, darkens on light ones).
pub(crate) fn tint(theme: &dyn Theme, fill: Color, alpha: u8) -> Color {
    Color::blend_over(theme.text_primary().with_alpha(alpha), fill)
}

fn brightness(c: Color) -> u32 {
    (c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114) / 1000
}

/// Recording helpers for widget paint tests.
#[cfg(test)]
#[path = "style_test_support.rs"]
pub(crate) mod test_support;
