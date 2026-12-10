// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geometry primitives, Length and Constraints.
//!
//! `Node::layout(constraints)` returns the size a widget consumes; containers
//! place children by passing each a `Constraints` whose `origin` is the
//! top-left of its slot, so all bounds are **screen-space** (absolute coords).

pub use crate::layout_cx::LayoutCx;

// ─── Geometry ────────────────────────────────────────────────────────────────

/// Width and height in pixels.
#[derive(Copy, Clone, Default, PartialEq, Debug)]
pub struct Size {
    /// Width in pixels.
    pub w: f32,
    /// Height in pixels.
    pub h: f32,
}

impl Size {
    /// Zero width and height.
    pub const ZERO: Self = Self { w: 0.0, h: 0.0 };
    /// Size of `w` by `h` pixels.
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// Position in screen-space pixels; `y` grows downward.
#[derive(Copy, Clone, Default, PartialEq, Debug)]
pub struct Point {
    /// Horizontal coordinate in pixels.
    pub x: f32,
    /// Vertical coordinate in pixels, growing downward.
    pub y: f32,
}

impl Point {
    /// The origin `(0, 0)`.
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };
    /// Point at `(x, y)`.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    /// The same point moved by `(dx, dy)`.
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }
}

/// Axis-aligned rectangle with float coordinates for layout precision.
#[derive(Copy, Clone, Default, PartialEq, Debug)]
pub struct Rect {
    /// Left edge in pixels.
    pub x: f32,
    /// Top edge in pixels.
    pub y: f32,
    /// Width in pixels.
    pub w: f32,
    /// Height in pixels.
    pub h: f32,
}

impl Rect {
    /// Empty rect at the origin.
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };
    /// Rect with top-left `(x, y)` and size `w` by `h`.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    /// Rect with top-left `origin` and the given `size`.
    pub fn from_origin_size(origin: Point, size: Size) -> Self {
        Self {
            x: origin.x,
            y: origin.y,
            w: size.w,
            h: size.h,
        }
    }
    /// Top-left corner.
    pub fn origin(self) -> Point {
        Point {
            x: self.x,
            y: self.y,
        }
    }
    /// Width and height.
    pub fn size(self) -> Size {
        Size {
            w: self.w,
            h: self.h,
        }
    }

    /// The same rect moved by `(dx, dy)`.
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    /// Whether `p` lies inside; left/top edges are inclusive, right/bottom exclusive.
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    /// Whether the rects overlap with positive area; touching edges do not count.
    pub fn intersects(self, other: Rect) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }

    /// Intersection of two rects, or `None` if they do not overlap.
    pub fn intersect(self, other: &Rect) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let x2 = (self.x + self.w).min(other.x + other.w);
        let y2 = (self.y + self.h).min(other.y + other.h);
        if x2 > x && y2 > y {
            Some(Rect {
                x,
                y,
                w: x2 - x,
                h: y2 - y,
            })
        } else {
            None
        }
    }

    /// Smallest axis-aligned rectangle enclosing both rects.
    pub fn union(self, other: Rect) -> Rect {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let x2 = (self.x + self.w).max(other.x + other.w);
        let y2 = (self.y + self.h).max(other.y + other.h);
        Rect {
            x,
            y,
            w: (x2 - x).max(0.0),
            h: (y2 - y).max(0.0),
        }
    }

    /// Shrink rect by uniform inset on all sides.
    pub fn inset(self, v: f32) -> Rect {
        Rect {
            x: self.x + v,
            y: self.y + v,
            w: (self.w - 2.0 * v).max(0.0),
            h: (self.h - 2.0 * v).max(0.0),
        }
    }
}

// ─── Length ──────────────────────────────────────────────────────────────────

/// How a widget declares its preferred size along one axis.
/// Mirrors `iced_core::Length` for API compatibility.
#[derive(Copy, Clone, PartialEq, Debug, Default)]
#[non_exhaustive]
pub enum Length {
    /// Expand to fill all remaining available space.
    Fill,
    /// Shrink to minimum content size.
    #[default]
    Shrink,
    /// Exact pixel size.
    Fixed(f32),
    /// Proportional fill: `FillPortion(n)` takes `n×` the unit share.
    FillPortion(u16),
}

impl Length {
    /// The extent along one axis, before the parent's `min`/`max` clamp.
    ///
    /// `available` is the constraint's `max` (`f32::INFINITY` when unbounded),
    /// `natural` the content's own size. Filling unbounded space takes the
    /// natural size; `FillPortion` is a `Fill` outside a flex container.
    pub fn resolve(self, available: f32, natural: f32) -> f32 {
        match self {
            Length::Fill | Length::FillPortion(_) if available.is_finite() => available,
            Length::Fill | Length::FillPortion(_) => natural,
            Length::Shrink => natural.min(available),
            Length::Fixed(px) => px,
        }
    }
}

impl From<f32> for Length {
    fn from(px: f32) -> Self {
        Length::Fixed(px)
    }
}

// ─── Constraints ─────────────────────────────────────────────────────────────

/// The `max` of an axis without a limit.
pub const UNBOUNDED: f32 = f32::INFINITY;

/// Space available to a widget during the layout pass.
///
/// `origin` is the top-left screen-space position assigned by the parent.
/// `min`/`max` bound the widget's allowed size. A `max` of [`UNBOUNDED`]
/// (`f32::INFINITY`) on an axis means the parent imposes no limit there (a
/// `ScrollArea`'s content height, a flex item being measured); a widget then
/// takes its natural size on that axis and never returns infinity.
#[derive(Copy, Clone, Debug)]
pub struct Constraints {
    /// Screen-space top-left corner for this widget's slot.
    pub origin: Point,
    /// Smallest size the widget may take.
    pub min: Size,
    /// Largest size the widget may take; [`UNBOUNDED`] on an axis means no limit.
    pub max: Size,
}

impl Constraints {
    /// Constraints at `origin` with zero minimum and the given `max`.
    pub fn new(origin: Point, max: Size) -> Self {
        Self {
            origin,
            min: Size::ZERO,
            max,
        }
    }

    /// Constraints for the root widget: the whole `screen`, anchored at `(0, 0)`.
    pub fn root(screen: Size) -> Self {
        Self {
            origin: Point::ZERO,
            min: Size::ZERO,
            max: screen,
        }
    }

    /// Clamp `desired` to fit within these constraints.
    ///
    /// Never panics: when `min > max` the minimum wins, and a NaN bound or
    /// size is ignored (`f32::max`/`min` return the other operand).
    pub fn constrain(self, desired: Size) -> Size {
        Size {
            w: desired.w.min(self.max.w).max(self.min.w),
            h: desired.h.min(self.max.h).max(self.min.h),
        }
    }

    /// Width for a widget that fills its slot: `max.w`, or `natural` when unbounded.
    pub fn fill_w(self, natural: f32) -> f32 {
        Length::Fill.resolve(self.max.w, natural)
    }

    /// Height for a widget that fills its slot: `max.h`, or `natural` when unbounded.
    pub fn fill_h(self, natural: f32) -> f32 {
        Length::Fill.resolve(self.max.h, natural)
    }

    /// Return inner constraints after stripping horizontal + vertical padding.
    pub fn shrink(self, dw: f32, dh: f32) -> Self {
        Self {
            origin: self.origin,
            min: Size::ZERO,
            max: Size {
                w: (self.max.w - dw).max(0.0),
                h: (self.max.h - dh).max(0.0),
            },
        }
    }

    /// Constraints for a child at `offset` within this slot.
    pub fn child(self, offset: Point, max: Size) -> Self {
        Self {
            origin: Point {
                x: self.origin.x + offset.x,
                y: self.origin.y + offset.y,
            },
            min: Size::ZERO,
            max,
        }
    }
}

// ─── Padding / Axis ──────────────────────────────────────────────────────────

/// Inner spacing on each side, in pixels.
#[derive(Copy, Clone, Default, Debug)]
pub struct Padding {
    /// Space above the content.
    pub top: f32,
    /// Space right of the content.
    pub right: f32,
    /// Space below the content.
    pub bottom: f32,
    /// Space left of the content.
    pub left: f32,
}

impl Padding {
    /// No padding.
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };
    /// The same padding `v` on all four sides.
    pub fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }
    /// Horizontal total: `left + right`.
    pub fn h_total(self) -> f32 {
        self.left + self.right
    }
    /// Vertical total: `top + bottom`.
    pub fn v_total(self) -> f32 {
        self.top + self.bottom
    }
}

/// A layout direction.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Axis {
    /// Along x (left to right).
    Horizontal,
    /// Along y (top to bottom).
    Vertical,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrain_never_panics_on_nan_or_inverted_bounds() {
        let mut c = Constraints::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0));
        c.min = Size::new(20.0, f32::NAN);
        let s = c.constrain(Size::new(f32::NAN, 5.0));
        assert_eq!(s.w, 20.0, "min wins over max");
        assert_eq!(s.h, 5.0, "a NaN bound is ignored");
    }
}
