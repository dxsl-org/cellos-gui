// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Affine`]: 2-D affine transforms (move, scale, rotate, skew).

use crate::layout::{Point, Rect};

/// An affine transform `[a b c d e f]`: a point `(x, y)` goes to
/// `(a x + c y + e, b x + d y + f)`. Compose with [`then`](Self::then).
///
/// ```
/// use lipos::math::Affine;
/// use lipos::layout::Point;
///
/// let t = Affine::translate(10.0, 0.0).then(Affine::scale(2.0, 2.0));
/// assert_eq!(t.map_point(Point::new(1.0, 1.0)), Point::new(12.0, 2.0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f32; 6]);

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// Leaves every point where it is.
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// Moves by `(x, y)`.
    pub const fn translate(x: f32, y: f32) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    /// Scales by `x` across and `y` down, about the origin.
    pub const fn scale(x: f32, y: f32) -> Self {
        Self([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    /// Rotates `degrees` clockwise (y grows down) about the origin.
    pub fn rotate(degrees: f32) -> Self {
        let r = degrees.to_radians();
        let (s, c) = (libm::sinf(r), libm::cosf(r));
        Self([c, s, -s, c, 0.0, 0.0])
    }

    /// `self` after `inner`: `self.then(inner).map_point(p)` is
    /// `self.map_point(inner.map_point(p))`.
    pub fn then(self, inner: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Affine([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }

    /// `self` applied about `center` instead of the origin.
    pub fn about(self, center: Point) -> Affine {
        Affine::translate(center.x, center.y)
            .then(self)
            .then(Affine::translate(-center.x, -center.y))
    }

    /// Where `p` goes.
    pub fn map_point(self, p: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        Point::new(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
    }

    /// The smallest axis-aligned rectangle holding `r` transformed.
    pub fn map_rect(self, r: Rect) -> Rect {
        if self.is_translation() {
            return r.offset(self.0[4], self.0[5]);
        }
        let corners = [
            Point::new(r.x, r.y),
            Point::new(r.x + r.w, r.y),
            Point::new(r.x, r.y + r.h),
            Point::new(r.x + r.w, r.y + r.h),
        ]
        .map(|p| self.map_point(p));
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in corners {
            (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// The transform undoing this one; `None` when it flattens the plane
    /// (or holds a non-finite number).
    pub fn invert(self) -> Option<Affine> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-12 || !self.0.iter().all(|v| v.is_finite()) {
            return None;
        }
        let inv = 1.0 / det;
        let (a2, b2, c2, d2) = (d * inv, -b * inv, -c * inv, a * inv);
        Some(Affine([
            a2,
            b2,
            c2,
            d2,
            -(a2 * e + c2 * f),
            -(b2 * e + d2 * f),
        ]))
    }

    /// Whether this only moves points.
    pub fn is_translation(self) -> bool {
        let [a, b, c, d, ..] = self.0;
        a == 1.0 && b == 0.0 && c == 0.0 && d == 1.0
    }

    /// Whether this is the identity.
    pub fn is_identity(self) -> bool {
        self == Self::IDENTITY
    }

    /// The uniform scale `s` when this is `scale(s, s)` (s > 0) followed by a
    /// move; `None` for any rotation, skew, flip or uneven scale.
    pub fn uniform_scale(self) -> Option<f32> {
        let [a, b, c, d, ..] = self.0;
        (b == 0.0 && c == 0.0 && a == d && a > 0.0 && a.is_finite()).then_some(a)
    }

    /// The most a length can grow (the larger column length).
    pub fn max_scale(self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        libm::sqrtf(a * a + b * b).max(libm::sqrtf(c * c + d * d))
    }

    /// How much lengths grow on average (the square root of the area scale).
    pub fn mean_scale(self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        libm::sqrtf(libm::fabsf(a * d - b * c))
    }
}

#[cfg(test)]
mod tests {
    use super::Affine;
    use crate::layout::{Point, Rect};

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4
    }

    #[test]
    fn invert_undoes_and_rects_bound_their_corners() {
        let t = Affine::rotate(30.0)
            .about(Point::new(5.0, 5.0))
            .then(Affine::scale(2.0, 3.0));
        let p = Point::new(3.0, -7.0);
        assert!(near(t.invert().unwrap().map_point(t.map_point(p)), p));
        assert!(Affine::scale(0.0, 1.0).invert().is_none());
        let r = Affine::rotate(90.0).map_rect(Rect::new(0.0, 0.0, 10.0, 4.0));
        assert!((r.x + 4.0).abs() < 1e-4 && (r.w - 4.0).abs() < 1e-4 && (r.h - 10.0).abs() < 1e-4);
        assert_eq!(Affine::scale(2.0, 2.0).uniform_scale(), Some(2.0));
        assert_eq!(Affine::rotate(10.0).uniform_scale(), None);
    }
}
