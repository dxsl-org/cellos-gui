// SPDX-License-Identifier: MIT OR Apache-2.0
//! 2D vector [`Path`], [`PathBuilder`], [`FillRule`] and [`StrokeStyle`] for
//! arbitrary curves, charts, diagrams and vector graphics.

extern crate alloc;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::f32::consts::FRAC_PI_2;

use super::Radii;
use crate::layout::{Point, Rect};
use crate::math::Affine;

/// One drawing command inside a [`Path`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    /// Start a new subpath at the point.
    MoveTo(Point),
    /// Straight line segment to the point.
    LineTo(Point),
    /// Quadratic Bezier curve with `(control, end)`.
    QuadTo(Point, Point),
    /// Cubic Bezier curve with `(control1, control2, end)`.
    CubicTo(Point, Point, Point),
    /// Close the current subpath back to its initial `MoveTo` point.
    Close,
}

/// Rule determining which regions lie inside a filled [`Path`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    /// Non-zero winding rule (default; standard for most vector shapes).
    #[default]
    NonZero,
    /// Even-odd parity rule (overlapping regions alternate filled/hollow).
    EvenOdd,
}

/// Shape of open subpath endpoints when stroking a [`Path`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineCap {
    /// Flat cap ending right at the endpoint.
    Butt,
    /// Semicircular cap extending half the stroke width past the endpoint.
    #[default]
    Round,
    /// Square cap extending half the stroke width past the endpoint.
    Square,
}

/// Corner join style between two consecutive segments of a stroked [`Path`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LineJoin {
    /// Sharp miter join up to `limit` times half-width; falls back to bevel past `limit`.
    Miter(f32),
    /// Circular arc join.
    #[default]
    Round,
    /// Flat beveled corner.
    Bevel,
}

/// Parameters controlling [`Canvas::stroke_path`](super::Canvas::stroke_path).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeStyle {
    /// Stroke width in pixels (must be positive and finite).
    pub width: f32,
    /// Endpoint cap style for open subpaths.
    pub cap: LineCap,
    /// Corner join style between segments.
    pub join: LineJoin,
}

impl StrokeStyle {
    /// Stroke of `width` pixels with [`LineCap::Round`] and [`LineJoin::Round`].
    pub const fn new(width: f32) -> Self {
        Self {
            width,
            cap: LineCap::Round,
            join: LineJoin::Round,
        }
    }

    /// Set the endpoint cap style.
    pub const fn with_cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    /// Set the corner join style.
    pub const fn with_join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }
}

/// Immutable, cheaply cloneable 2D vector path with precomputed bounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    cmds: Arc<[PathCmd]>,
    bounds: Rect,
}

impl Path {
    /// Start constructing a new path with [`PathBuilder`].
    pub fn builder() -> PathBuilder {
        PathBuilder::new()
    }

    /// The path's drawing commands.
    pub fn cmds(&self) -> &[PathCmd] {
        &self.cmds
    }

    /// Tight bounding box of the path's control points.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether the path contains no commands.
    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    /// Return a copy of this path with every point transformed by `t`.
    pub fn transformed(&self, t: Affine) -> Self {
        if t.is_identity() {
            return self.clone();
        }
        let mut b = PathBuilder::with_capacity(self.cmds.len());
        for &cmd in self.cmds.iter() {
            match cmd {
                PathCmd::MoveTo(p) => {
                    b.move_to(t.map_point(p));
                }
                PathCmd::LineTo(p) => {
                    b.line_to(t.map_point(p));
                }
                PathCmd::QuadTo(c, e) => {
                    b.quad_to(t.map_point(c), t.map_point(e));
                }
                PathCmd::CubicTo(c1, c2, e) => {
                    b.cubic_to(t.map_point(c1), t.map_point(c2), t.map_point(e));
                }
                PathCmd::Close => {
                    b.close();
                }
            }
        }
        b.build()
    }
}

/// Imperative builder producing an immutable [`Path`].
#[derive(Clone, Debug, Default)]
pub struct PathBuilder {
    cmds: Vec<PathCmd>,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    has_point: bool,
}

impl PathBuilder {
    /// Create an empty builder.
    pub fn new() -> Self {
        Self {
            cmds: Vec::new(),
            min_x: f32::INFINITY,
            min_y: f32::INFINITY,
            max_x: f32::NEG_INFINITY,
            max_y: f32::NEG_INFINITY,
            has_point: false,
        }
    }

    /// Create an empty builder reserving space for `cap` commands.
    pub fn with_capacity(cap: usize) -> Self {
        let mut s = Self::new();
        s.cmds.reserve(cap);
        s
    }

    fn include(&mut self, p: Point) {
        if p.x.is_finite() && p.y.is_finite() {
            self.min_x = self.min_x.min(p.x);
            self.min_y = self.min_y.min(p.y);
            self.max_x = self.max_x.max(p.x);
            self.max_y = self.max_y.max(p.y);
            self.has_point = true;
        }
    }

    /// Start a new subpath at `p`.
    pub fn move_to(&mut self, p: Point) -> &mut Self {
        self.include(p);
        self.cmds.push(PathCmd::MoveTo(p));
        self
    }

    /// Add a straight line segment to `p`.
    pub fn line_to(&mut self, p: Point) -> &mut Self {
        self.include(p);
        self.cmds.push(PathCmd::LineTo(p));
        self
    }

    /// Add a quadratic Bezier curve with control point `ctrl` ending at `to`.
    pub fn quad_to(&mut self, ctrl: Point, to: Point) -> &mut Self {
        self.include(ctrl);
        self.include(to);
        self.cmds.push(PathCmd::QuadTo(ctrl, to));
        self
    }

    /// Add a cubic Bezier curve with control points `(c1, c2)` ending at `to`.
    pub fn cubic_to(&mut self, c1: Point, c2: Point, to: Point) -> &mut Self {
        self.include(c1);
        self.include(c2);
        self.include(to);
        self.cmds.push(PathCmd::CubicTo(c1, c2, to));
        self
    }

    /// Close the active subpath.
    pub fn close(&mut self) -> &mut Self {
        self.cmds.push(PathCmd::Close);
        self
    }

    /// Append a closed axis-aligned rectangle subpath.
    pub fn rect(&mut self, r: Rect) -> &mut Self {
        self.move_to(Point::new(r.x, r.y))
            .line_to(Point::new(r.x + r.w, r.y))
            .line_to(Point::new(r.x + r.w, r.y + r.h))
            .line_to(Point::new(r.x, r.y + r.h))
            .close()
    }

    /// Append a closed rounded rectangle subpath.
    pub fn round_rect(&mut self, r: Rect, radii: Radii) -> &mut Self {
        if r.w <= 0.0 || r.h <= 0.0 {
            return self;
        }
        let cap = (r.w * 0.5).min(r.h * 0.5);
        let tl = radii.top_left.clamp(0.0, cap);
        let tr = radii.top_right.clamp(0.0, cap);
        let br = radii.bottom_right.clamp(0.0, cap);
        let bl = radii.bottom_left.clamp(0.0, cap);
        const K: f32 = 0.552_284_8;
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);

        self.move_to(Point::new(x0 + tl, y0));
        self.line_to(Point::new(x1 - tr, y0));
        if tr > 0.0 {
            self.cubic_to(
                Point::new(x1 - tr * (1.0 - K), y0),
                Point::new(x1, y0 + tr * (1.0 - K)),
                Point::new(x1, y0 + tr),
            );
        }
        self.line_to(Point::new(x1, y1 - br));
        if br > 0.0 {
            self.cubic_to(
                Point::new(x1, y1 - br * (1.0 - K)),
                Point::new(x1 - br * (1.0 - K), y1),
                Point::new(x1 - br, y1),
            );
        }
        self.line_to(Point::new(x0 + bl, y1));
        if bl > 0.0 {
            self.cubic_to(
                Point::new(x0 + bl * (1.0 - K), y1),
                Point::new(x0, y1 - bl * (1.0 - K)),
                Point::new(x0, y1 - bl),
            );
        }
        self.line_to(Point::new(x0, y0 + tl));
        if tl > 0.0 {
            self.cubic_to(
                Point::new(x0, y0 + tl * (1.0 - K)),
                Point::new(x0 + tl * (1.0 - K), y0),
                Point::new(x0 + tl, y0),
            );
        }
        self.close()
    }

    /// Append a closed circle centered at `center` with `radius`.
    pub fn circle(&mut self, center: Point, radius: f32) -> &mut Self {
        self.ellipse(center, radius, radius)
    }

    /// Append a closed axis-aligned ellipse centered at `center` with radii `(rx, ry)`.
    pub fn ellipse(&mut self, center: Point, rx: f32, ry: f32) -> &mut Self {
        if rx <= 0.0 || ry <= 0.0 || !rx.is_finite() || !ry.is_finite() {
            return self;
        }
        const K: f32 = 0.552_284_8;
        let (cx, cy, kx, ky) = (center.x, center.y, rx * K, ry * K);
        self.move_to(Point::new(cx + rx, cy))
            .cubic_to(
                Point::new(cx + rx, cy + ky),
                Point::new(cx + kx, cy + ry),
                Point::new(cx, cy + ry),
            )
            .cubic_to(
                Point::new(cx - kx, cy + ry),
                Point::new(cx - rx, cy + ky),
                Point::new(cx - rx, cy),
            )
            .cubic_to(
                Point::new(cx - rx, cy - ky),
                Point::new(cx - kx, cy - ry),
                Point::new(cx, cy - ry),
            )
            .cubic_to(
                Point::new(cx + kx, cy - ry),
                Point::new(cx + rx, cy - ky),
                Point::new(cx + rx, cy),
            )
            .close()
    }

    /// Append a circular arc of `radius` about `center` starting at
    /// `start_rad` (radians, clockwise from +X) sweeping `sweep_rad` radians.
    pub fn arc(&mut self, center: Point, radius: f32, start_rad: f32, sweep_rad: f32) -> &mut Self {
        if radius <= 0.0 || sweep_rad == 0.0 || !radius.is_finite() || !sweep_rad.is_finite() {
            return self;
        }
        let sweep = sweep_rad.clamp(-core::f32::consts::TAU, core::f32::consts::TAU);
        let segs = (libm::ceilf(libm::fabsf(sweep) / FRAC_PI_2) as usize).clamp(1, 4);
        let step = sweep / segs as f32;
        let alpha = (4.0 / 3.0) * libm::tanf(step * 0.25);
        let mut a0 = start_rad;
        let p0 = Point::new(
            center.x + radius * libm::cosf(a0),
            center.y + radius * libm::sinf(a0),
        );
        self.move_to(p0);
        for _ in 0..segs {
            let a1 = a0 + step;
            let (c0, s0) = (libm::cosf(a0), libm::sinf(a0));
            let (c1, s1) = (libm::cosf(a1), libm::sinf(a1));
            let c_p1 = Point::new(
                center.x + radius * (c0 - alpha * s0),
                center.y + radius * (s0 + alpha * c0),
            );
            let c_p2 = Point::new(
                center.x + radius * (c1 + alpha * s1),
                center.y + radius * (s1 - alpha * c1),
            );
            let end = Point::new(center.x + radius * c1, center.y + radius * s1);
            self.cubic_to(c_p1, c_p2, end);
            a0 = a1;
        }
        self
    }

    /// Append a closed polygon through `points`.
    pub fn polygon(&mut self, points: &[Point]) -> &mut Self {
        let Some((&first, rest)) = points.split_first() else {
            return self;
        };
        self.move_to(first);
        for &p in rest {
            self.line_to(p);
        }
        self.close()
    }

    /// Finish building and return the immutable [`Path`].
    pub fn build(self) -> Path {
        let bounds = if self.has_point {
            Rect::new(
                self.min_x,
                self.min_y,
                (self.max_x - self.min_x).max(0.0),
                (self.max_y - self.min_y).max(0.0),
            )
        } else {
            Rect::ZERO
        };
        Path {
            cmds: Arc::from(self.cmds),
            bounds,
        }
    }
}
