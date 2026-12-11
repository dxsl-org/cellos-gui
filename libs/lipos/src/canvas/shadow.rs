// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`BoxShadow`]: a soft shadow cast by a rounded box.

use super::Color;

/// A soft shadow cast by a rounded box, drawn before (under) the box.
///
/// It is darkest (`color`, alpha included) along the box's outline moved by
/// the offset and fades to nothing `blur` pixels out; with `blur` 0 it is a
/// hard copy of the box's shape. A backend leaves the box's own pixels alone
/// when the shadow is blurred, so a translucent box does not show it through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxShadow {
    /// Shadow color; its alpha is the opacity at the outline.
    pub color: Color,
    /// Fade distance in pixels, 0 to [`MAX_BLUR`](Self::MAX_BLUR).
    pub blur: f32,
    /// Horizontal offset from the box (positive: right), at most
    /// [`MAX_OFFSET`](Self::MAX_OFFSET) either way.
    pub offset_x: f32,
    /// Vertical offset from the box (positive: down), at most
    /// [`MAX_OFFSET`](Self::MAX_OFFSET) either way.
    pub offset_y: f32,
}

impl BoxShadow {
    /// Largest blur, in logical pixels.
    pub const MAX_BLUR: f32 = 32.0;
    /// Largest offset either way, in logical pixels.
    pub const MAX_OFFSET: f32 = 32.0;
    /// How far past its box any shadow can reach: widgets may paint this far
    /// outside their bounds, so painting culls with this margin.
    pub const REACH: f32 = Self::MAX_BLUR + Self::MAX_OFFSET;

    /// The shadow with blur and offsets in range (non-finite values are 0).
    pub fn clamped(&self) -> Self {
        let fit = |v: f32, max: f32| {
            if v.is_finite() {
                v.clamp(-max, max)
            } else {
                0.0
            }
        };
        Self {
            color: self.color,
            blur: fit(self.blur, Self::MAX_BLUR).max(0.0),
            offset_x: fit(self.offset_x, Self::MAX_OFFSET),
            offset_y: fit(self.offset_y, Self::MAX_OFFSET),
        }
    }

    /// Whether drawing it changes any pixel: a visible color, and a blur or an
    /// offset that lets it show past the box.
    pub fn is_visible(&self) -> bool {
        self.color.a() > 0 && (self.blur > 0.0 || self.offset_x != 0.0 || self.offset_y != 0.0)
    }
}
