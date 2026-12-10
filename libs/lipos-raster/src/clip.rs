// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Segment clipping, so a 1px line walks only the pixels it can draw.

/// Clip the segment `p0`–`p1` to the inclusive pixel box `min`–`max`
/// (Liang–Barsky). Returns the visible part, or `None` when nothing of it is
/// inside. A segment already inside is returned unchanged, so lines that fit
/// draw exactly the pixels they always did; clipped ends are rounded to the
/// nearest pixel on the box.
pub fn clip_segment(
    p0: (i64, i64),
    p1: (i64, i64),
    min: (i64, i64),
    max: (i64, i64),
) -> Option<((i64, i64), (i64, i64))> {
    if min.0 > max.0 || min.1 > max.1 {
        return None;
    }
    let inside = |p: (i64, i64)| p.0 >= min.0 && p.0 <= max.0 && p.1 >= min.1 && p.1 <= max.1;
    if inside(p0) && inside(p1) {
        return Some((p0, p1));
    }
    let (x0, y0) = (p0.0 as f64, p0.1 as f64);
    let (dx, dy) = ((p1.0 - p0.0) as f64, (p1.1 - p0.1) as f64);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, x0 - min.0 as f64),
        (dx, max.0 as f64 - x0),
        (-dy, y0 - min.1 as f64),
        (dy, max.1 as f64 - y0),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return None;
                }
                t1 = t1.min(r);
            }
        }
    }
    let at = |t: f64| {
        let snap = |v: f64, lo: i64, hi: i64| ((v + 0.5) as i64).clamp(lo, hi);
        (
            snap(x0 + t * dx, min.0, max.0),
            snap(y0 + t * dy, min.1, max.1),
        )
    };
    Some((at(t0), at(t1)))
}
