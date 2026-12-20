// SPDX-License-Identifier: MIT OR Apache-2.0
//! What shapes are filled with ([`Paint`]: a color or a linear gradient) and
//! their corner radii ([`Radii`]).

extern crate alloc;
use alloc::vec::Vec;

use super::Color;
use crate::layout::{Point, Rect};

/// Corner radii in pixels, clockwise from the top left. A backend clamps each
/// to half the shape's shorter side; the CPU canvas rounds to whole pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii {
    /// Top-left corner.
    pub top_left: f32,
    /// Top-right corner.
    pub top_right: f32,
    /// Bottom-right corner.
    pub bottom_right: f32,
    /// Bottom-left corner.
    pub bottom_left: f32,
}

impl Radii {
    /// Square corners.
    pub const ZERO: Self = Self::all(0.0);

    /// `r` on every corner.
    pub const fn all(r: f32) -> Self {
        Self {
            top_left: r,
            top_right: r,
            bottom_right: r,
            bottom_left: r,
        }
    }

    /// Whether every corner is square.
    pub fn is_zero(&self) -> bool {
        *self == Self::ZERO
    }

    /// Whole-pixel radii for rasterization (negative and non-finite are 0).
    pub fn pixels(&self) -> lipos_raster::Radii {
        let px = |r: f32| {
            if r.is_finite() && r > 0.0 {
                (r + 0.5) as u32
            } else {
                0
            }
        };
        lipos_raster::Radii {
            top_left: px(self.top_left),
            top_right: px(self.top_right),
            bottom_right: px(self.bottom_right),
            bottom_left: px(self.bottom_left),
        }
    }
}

/// One color of a [`LinearGradient`] at `offset` along it (0 = start, 1 = end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// Position along the gradient line, 0 to 1.
    pub offset: f32,
    /// Color at that position.
    pub color: Color,
}

/// Colors blended along a line through the shape's center.
///
/// `angle` is in degrees, as in CSS: 0 runs from the bottom up, 90 from left to
/// right. The line is long enough that the stops at 0 and 1 meet the shape's
/// corners. Stops are in increasing `offset`; before the first and after the
/// last, their colors continue.
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    /// Direction in degrees.
    pub angle: f32,
    /// Colors along the line.
    pub stops: Vec<GradientStop>,
}

/// Colors blended in rings around a point of the shape.
///
/// `center` is a fraction of the shape's width and height (`(0.5, 0.5)` is
/// its middle); `radius` a fraction of the distance from the center to the
/// shape's farthest corner (1: the last stop reaches that corner, as CSS's
/// `farthest-corner`). Stops are in increasing `offset`; past the last, its
/// color continues.
#[derive(Clone, Debug, PartialEq)]
pub struct RadialGradient {
    /// Center, as fractions of the shape's width and height.
    pub center: Point,
    /// Radius, as a fraction of the distance to the farthest corner.
    pub radius: f32,
    /// Colors from the center out.
    pub stops: Vec<GradientStop>,
}

/// What a shape is filled or outlined with. More kinds may come, so match
/// with a wildcard arm.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Paint {
    /// One color.
    Solid(Color),
    /// A linear gradient across the shape.
    Linear(LinearGradient),
    /// A radial gradient around a point of the shape.
    Radial(RadialGradient),
}

impl Default for Paint {
    fn default() -> Self {
        Self::Solid(Color::TRANSPARENT)
    }
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

impl Paint {
    /// A gradient at `angle` degrees through `colors`, evenly spaced.
    pub fn linear(angle: f32, colors: impl IntoIterator<Item = Color>) -> Self {
        let colors: Vec<Color> = colors.into_iter().collect();
        let last = colors.len().saturating_sub(1).max(1) as f32;
        let stops = colors
            .iter()
            .enumerate()
            .map(|(i, &color)| GradientStop {
                offset: i as f32 / last,
                color,
            })
            .collect();
        Self::Linear(LinearGradient { angle, stops })
    }

    /// A radial gradient from the shape's middle out to its corners through
    /// `colors`, evenly spaced.
    pub fn radial(colors: impl IntoIterator<Item = Color>) -> Self {
        let Self::Linear(LinearGradient { stops, .. }) = Self::linear(0.0, colors) else {
            unreachable!("linear builds a linear gradient")
        };
        Self::Radial(RadialGradient {
            center: Point::new(0.5, 0.5),
            radius: 1.0,
            stops,
        })
    }

    /// The color, when the paint is one color.
    pub fn solid(&self) -> Option<Color> {
        match self {
            Self::Solid(c) => Some(*c),
            Self::Linear(_) | Self::Radial(_) => None,
        }
    }

    /// Whether the paint draws nothing.
    pub fn is_transparent(&self) -> bool {
        let clear = |stops: &[GradientStop]| stops.iter().all(|s| s.color.a() == 0);
        match self {
            Self::Solid(c) => c.a() == 0,
            Self::Linear(g) => clear(&g.stops),
            Self::Radial(g) => clear(&g.stops),
        }
    }
}

impl RadialGradient {
    /// Center in pixels and effective reach radius over unsnapped `rect`.
    pub fn params(&self, rect: Rect) -> (Point, f32) {
        let cx = rect.x + rect.w * self.center.x;
        let cy = rect.y + rect.h * self.center.y;
        let far_x = (cx - rect.x).abs().max((rect.x + rect.w - cx).abs());
        let far_y = (cy - rect.y).abs().max((rect.y + rect.h - cy).abs());
        let reach = libm::sqrtf(far_x * far_x + far_y * far_y) * self.radius;
        (Point::new(cx, cy), reach)
    }

    /// The color function of this gradient over `rect`: pixel `(x, y)` (its
    /// center) to a color.
    pub(crate) fn shader(&self, rect: Rect) -> impl Fn(i64, i64) -> Color + '_ {
        let (center, reach) = self.params(rect);
        move |x, y| {
            let (dx, dy) = (x as f32 + 0.5 - center.x, y as f32 + 0.5 - center.y);
            let t = if reach > 0.0 {
                libm::sqrtf(dx * dx + dy * dy) / reach
            } else {
                1.0
            };
            stop_color(&self.stops, t)
        }
    }

    /// The color at `t` from the center (0) to the radius (1).
    pub fn at(&self, t: f32) -> Color {
        stop_color(&self.stops, t)
    }
}

impl LinearGradient {
    /// Center in pixels, unit direction vector `(dx, dy)` and gradient line
    /// length over unsnapped `rect`.
    pub fn params(&self, rect: Rect) -> (Point, Point, f32) {
        let radians = self.angle.to_radians();
        let (dx, dy) = (libm::sinf(radians), -libm::cosf(radians));
        let length = (rect.w * dx).abs() + (rect.h * dy).abs();
        let center = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        (center, Point::new(dx, dy), length)
    }

    /// The color function of this gradient over `rect`: pixel `(x, y)` (its
    /// center) to a color.
    pub(crate) fn shader(&self, rect: Rect) -> impl Fn(i64, i64) -> Color + '_ {
        let (center, dir, length) = self.params(rect);
        move |x, y| {
            let (px, py) = (x as f32 + 0.5 - center.x, y as f32 + 0.5 - center.y);
            let t = if length > 0.0 {
                (px * dir.x + py * dir.y) / length + 0.5
            } else {
                0.0
            };
            self.at(t)
        }
    }

    /// The color at `t` along the line.
    pub fn at(&self, t: f32) -> Color {
        stop_color(&self.stops, t)
    }
}

/// The color of `stops` at `t`.
fn stop_color(stops: &[GradientStop], t: f32) -> Color {
    {
        let Some(first) = stops.first() else {
            return Color::TRANSPARENT;
        };
        if t <= first.offset {
            return first.color;
        }
        for pair in stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.offset {
                let span = b.offset - a.offset;
                let f = if span > 0.0 {
                    (t - a.offset) / span
                } else {
                    1.0
                };
                return mix(a.color, b.color, f);
            }
        }
        stops[stops.len() - 1].color
    }
}

fn mix(a: Color, b: Color, f: f32) -> Color {
    let f = f.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f + 0.5) as u8;
    Color::rgba(
        ch(a.r(), b.r()),
        ch(a.g(), b.g()),
        ch(a.b(), b.b()),
        ch(a.a(), b.a()),
    )
}
