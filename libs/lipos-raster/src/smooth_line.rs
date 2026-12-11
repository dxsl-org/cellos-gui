// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Anti-aliased 1px lines (Xiaolin Wu).

use super::{Bgra, Canvas};

impl Canvas<'_> {
    /// A 1px anti-aliased line from (`x0`, `y0`) to (`x1`, `y1`), both ends
    /// included. Coordinates name pixels: an axis-aligned line on whole
    /// coordinates covers exactly the pixels of [`Canvas::line`]; a slanted one
    /// splits each step between the two nearest pixels across it.
    pub fn line_smooth(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: Bgra) {
        let [x0, y0, x1, y1] = [x0, y0, x1, y1].map(f64::from);
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return;
        }
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        // Walk along the major axis `u`; `v` is the minor one.
        let (mut u0, mut v0, mut u1, mut v1) = if steep {
            (y0, x0, y1, x1)
        } else {
            (x0, y0, x1, y1)
        };
        if u0 > u1 {
            (u0, v0, u1, v1) = (u1, v1, u0, v0);
        }
        let slope = if u1 == u0 { 0.0 } else { (v1 - v0) / (u1 - u0) };
        let (lo, hi) = if steep {
            (self.y0, self.y1)
        } else {
            (self.x0, self.x1)
        };
        let first = round(u0).max(lo as f64 - 1.0) as i64;
        let last = round(u1).min(hi as f64) as i64;
        for u in first..=last {
            let v = v0 + slope * (u as f64 - u0);
            let base = floor(v);
            let frac = v - base;
            let near = ((1.0 - frac) * 256.0 + 0.5) as u32;
            let base = base as i64;
            self.dot(steep, u, base, near.min(256), color);
            self.dot(steep, u, base + 1, 256 - near.min(256), color);
        }
    }

    fn dot(&mut self, steep: bool, u: i64, v: i64, cov: u32, mut color: Bgra) {
        if cov == 0 {
            return;
        }
        color[3] = ((u32::from(color[3]) * cov + 128) >> 8) as u8;
        let (x, y) = if steep { (v, u) } else { (u, v) };
        self.pixel(x, y, color);
    }
}

fn floor(v: f64) -> f64 {
    let t = v as i64 as f64;
    if t > v {
        t - 1.0
    } else {
        t
    }
}

fn round(v: f64) -> f64 {
    floor(v + 0.5)
}
