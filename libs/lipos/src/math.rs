// SPDX-License-Identifier: MIT OR Apache-2.0
//! Number conversions `no_std` lacks on `f32`, as `.lipos` uses them
//! (`round(x)`, `floor(x)`, `ceil(x)`), and 2-D [`Affine`] transforms.

#[path = "math_affine.rs"]
mod affine;
pub use affine::Affine;

/// `x` to the nearest int (halves away from zero), saturating.
pub fn round(x: f32) -> i32 {
    libm::roundf(x) as i32
}

/// The largest int not above `x`, saturating.
pub fn floor(x: f32) -> i32 {
    libm::floorf(x) as i32
}

/// The smallest int not below `x`, saturating.
pub fn ceil(x: f32) -> i32 {
    libm::ceilf(x) as i32
}
