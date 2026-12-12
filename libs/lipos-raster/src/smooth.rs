// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Anti-aliased fills, outlines and lines.
//!
//! Straight edges still land on whole pixels; only rounded corners and lines get
//! partial coverage. Coverage is `clamp(0.5 − d, 0, 1)` of the signed distance
//! `d` from the pixel center to the corner circle, in 1/256 px with integer
//! math, so the result is the same on every target.

use super::{Bgra, Canvas, RoundRect};

/// Full coverage.
pub const OPAQUE: u32 = 256;

impl RoundRect {
    /// Coverage of pixel (`col`, `row`) of the shape (0 = top-left pixel), from
    /// 0 (outside) to [`OPAQUE`] (inside).
    pub fn coverage(&self, col: u32, row: u32) -> u32 {
        if col >= self.w || row >= self.h {
            return 0;
        }
        let r = self.corner_at(col, row);
        let (from_left, from_top) = (col.min(self.w - 1 - col), row.min(self.h - 1 - row));
        if r == 0 || from_left >= r || from_top >= r {
            return OPAQUE;
        }
        corner_coverage(r, from_left, from_top)
    }

    /// The clamped radius of the corner whose quadrant holds the pixel.
    fn corner_at(&self, col: u32, row: u32) -> u32 {
        let left = 2 * col < self.w;
        let top = 2 * row < self.h;
        let r = match (top, left) {
            (true, true) => self.radii.top_left,
            (true, false) => self.radii.top_right,
            (false, false) => self.radii.bottom_right,
            (false, true) => self.radii.bottom_left,
        };
        self.clamp(r)
    }

    /// The columns of `row` that are fully covered, as a half-open range.
    fn solid_span(&self, row: u32) -> (u32, u32) {
        let edge = |r: u32, from_top: u32| {
            if from_top >= r {
                return 0;
            }
            (0..r)
                .find(|&c| corner_coverage(r, c, from_top) == OPAQUE)
                .unwrap_or(r)
        };
        let from_top = row.min(self.h - 1 - row);
        let top = 2 * row < self.h;
        let (rl, rr) = if top {
            (self.radii.top_left, self.radii.top_right)
        } else {
            (self.radii.bottom_left, self.radii.bottom_right)
        };
        let left = edge(self.clamp(rl), from_top);
        let right = self.w - edge(self.clamp(rr), from_top);
        (left, right.max(left))
    }
}

/// Coverage of the pixel `col`, `row` pixels in from both sides of a corner of
/// radius `r` (both below `r`).
fn corner_coverage(r: u32, col: u32, row: u32) -> u32 {
    // Doubled coordinates of the pixel center relative to the circle center.
    let dx = u64::from(2 * (r - col) - 1);
    let dy = u64::from(2 * (r - row) - 1);
    let dist256 = isqrt64((dx * dx + dy * dy) * 16384) as i64;
    (128 - (dist256 - 256 * i64::from(r))).clamp(0, i64::from(OPAQUE)) as u32
}

pub(crate) fn isqrt64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let (mut x, mut y) = (n, n / 2 + (n & 1));
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

impl Canvas<'_> {
    /// Fill `shape` with anti-aliased corners; each pixel's color comes from
    /// `paint(x, y)`, or is `solid`.
    pub fn fill_round_smooth(
        &mut self,
        shape: &RoundRect,
        solid: Option<Bgra>,
        mut paint: impl FnMut(i64, i64) -> Bgra,
    ) {
        for row in self.rows(shape) {
            self.fill_row(shape, row, solid, &mut paint);
        }
    }

    /// A band `width` pixels wide along the inside of `shape`, anti-aliased
    /// where it curves: the shape minus the shape inset by `width`.
    pub fn stroke_round_smooth(
        &mut self,
        shape: &RoundRect,
        width: u32,
        solid: Option<Bgra>,
        mut paint: impl FnMut(i64, i64) -> Bgra,
    ) {
        let width = width.max(1);
        let inner = shape.inset(width);
        let (x, top) = (i64::from(shape.x), i64::from(shape.y));
        for row in self.rows(shape) {
            let hole = inner.filter(|i| row >= width && row - width < i.h);
            let Some(i) = hole else {
                self.fill_row(shape, row, solid, &mut paint);
                continue;
            };
            let (h0, h1) = i.solid_span(row - width);
            let (h0, h1) = (h0 + width, h1 + width);
            for col in (0..h0).chain(h1..shape.w) {
                let inside = |c: u32| {
                    c.checked_sub(width)
                        .map_or(0, |c| i.coverage(c, row - width))
                };
                let cov = shape.coverage(col, row).saturating_sub(inside(col));
                let px = x + i64::from(col);
                self.shade(top + i64::from(row), px, px + 1, cov, solid, &mut paint);
            }
        }
    }

    fn fill_row(
        &mut self,
        shape: &RoundRect,
        row: u32,
        solid: Option<Bgra>,
        paint: &mut impl FnMut(i64, i64) -> Bgra,
    ) {
        let (x, y) = (i64::from(shape.x), i64::from(shape.y) + i64::from(row));
        let (s0, s1) = shape.solid_span(row);
        for col in (0..s0).chain(s1..shape.w) {
            let px = x + i64::from(col);
            self.shade(y, px, px + 1, shape.coverage(col, row), solid, paint);
        }
        let (x0, x1) = (x + i64::from(s0), x + i64::from(s1));
        self.shade(y, x0, x1, OPAQUE, solid, paint);
    }

    /// Paint `x0..x1` of row `y` at coverage `cov` (0–[`OPAQUE`]).
    fn shade(
        &mut self,
        y: i64,
        x0: i64,
        x1: i64,
        cov: u32,
        solid: Option<Bgra>,
        paint: &mut impl FnMut(i64, i64) -> Bgra,
    ) {
        let (x0, x1) = (x0.max(self.x0), x1.min(self.x1));
        if cov == 0 || y < self.y0 || y >= self.y1 || x0 >= x1 {
            return;
        }
        if let (Some(color), OPAQUE) = (solid, cov) {
            self.span(y, x0, x1, color);
            return;
        }
        for px in x0..x1 {
            let mut color = solid.unwrap_or_else(|| paint(px, y));
            color[3] = ((u32::from(color[3]) * cov + 128) >> 8) as u8;
            self.span(y, px, px + 1, color);
        }
    }
}
