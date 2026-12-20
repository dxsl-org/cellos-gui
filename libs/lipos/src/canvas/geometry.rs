// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared integer geometry and snapping rules used by both the CPU canvas and
//! GPU backends so pixel placement matches by construction.

use super::{BoxShadow, Radii};
use crate::layout::Rect;
use lipos_raster::RoundRect;

/// Maximum clip stack depth; pushes beyond this are absorbed together with
/// their matching pops.
pub const CLIP_STACK_DEPTH: usize = 32;

/// Snap `rect` and `radii` to the whole-pixel [`RoundRect`] that both the CPU
/// and GPU canvases draw. Non-finite or empty rectangles return `None`.
pub fn pixel_shape(rect: Rect, radii: Radii) -> Option<RoundRect> {
    if !rect.x.is_finite() || !rect.y.is_finite() || !rect.w.is_finite() || !rect.h.is_finite() {
        return None;
    }
    let (x0, y0) = (rect.x as i32, rect.y as i32);
    let (x1, y1) = ((rect.x + rect.w) as i32, (rect.y + rect.h) as i32);
    (x1 > x0 && y1 > y0)
        .then(|| RoundRect::new(x0, y0, x1.abs_diff(x0), y1.abs_diff(y0), radii.pixels()))
}

/// Whole-pixel clip bounds `(x0, y0, x1, y1)` by truncation, matching
/// [`FramebufferCanvas`](super::FramebufferCanvas).
pub fn clip_ints(rect: Rect) -> (i32, i32, i32, i32) {
    (
        rect.x as i32,
        rect.y as i32,
        (rect.x + rect.w) as i32,
        (rect.y + rect.h) as i32,
    )
}

/// Whole-pixel stroke width (rounded to nearest integer, minimum 1 px).
pub fn stroke_px(width: f32) -> u32 {
    if width.is_finite() && width > 1.0 {
        (width + 0.5) as u32
    } else {
        1
    }
}

/// Whole-pixel `(offset_x, offset_y, spread)` for a visible [`BoxShadow`];
/// `None` when the shadow draws nothing.
pub fn shadow_params(shadow: &BoxShadow) -> Option<(i32, i32, u32)> {
    if !shadow.is_visible() {
        return None;
    }
    let px = |v: f32| {
        if v.is_finite() {
            libm::roundf(v) as i32
        } else {
            0
        }
    };
    let offset_x = px(shadow.offset_x);
    let offset_y = px(shadow.offset_y);
    let spread = (px(shadow.blur).max(0) as u32).min(lipos_raster::MAX_SPREAD);
    Some((offset_x, offset_y, spread))
}

#[cfg(test)]
mod tests {
    use super::pixel_shape;
    use crate::canvas::Radii;
    use crate::layout::Rect;

    #[test]
    fn pixel_shape_handles_i32_spanning_rects_without_overflow() {
        let shape = pixel_shape(Rect::new(-2.0e9, -2.0e9, 4.0e9, 4.0e9), Radii::ZERO)
            .expect("spanning rect must not overflow i32 subtraction");
        assert_eq!(shape.x, -2_000_000_000);
        assert_eq!(shape.y, -2_000_000_000);
        assert_eq!(shape.w, 4_000_000_000);
        assert_eq!(shape.h, 4_000_000_000);
    }
}
