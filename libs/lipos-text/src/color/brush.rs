// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! The colour a `COLR` brush gives at a point (solid, linear, radial and
//! sweep gradients with their extend modes), and how one layer composites
//! onto another.

use read_fonts::model::glyph::color::{Brush, ColorStop, CompositeMode, Extend};
use read_fonts::tables::cpal::ColorRecord;
use read_fonts::types::Point;

/// Premultiplied RGBA, 0–1.
pub(super) type Rgba = [f32; 4];

/// The palette entry used for the text colour (0xFFFF): drawn black, since a
/// cached colour glyph does not know the text colour.
const FOREGROUND: Rgba = [0.0, 0.0, 0.0, 1.0];

/// `index` in `palette`, times `alpha`, premultiplied.
fn palette_color(palette: &[ColorRecord], index: u16, alpha: f32) -> Rgba {
    let straight = match palette.get(usize::from(index)) {
        Some(c) => [
            f32::from(c.red) / 255.0,
            f32::from(c.green) / 255.0,
            f32::from(c.blue) / 255.0,
            f32::from(c.alpha) / 255.0,
        ],
        None => FOREGROUND,
    };
    let a = straight[3] * alpha.clamp(0.0, 1.0);
    [straight[0] * a, straight[1] * a, straight[2] * a, a]
}

/// The colour of `brush` at `p` (font units).
pub(super) fn color_at(brush: &Brush<'_>, palette: &[ColorRecord], p: Point<f32>) -> Rgba {
    match *brush {
        Brush::Solid {
            palette_index,
            alpha,
        } => palette_color(palette, palette_index, alpha),
        Brush::LinearGradient {
            p0,
            p1,
            color_stops,
            extend,
        } => {
            let (dx, dy) = (p1.x - p0.x, p1.y - p0.y);
            let len = dx * dx + dy * dy;
            let t = if len > 0.0 {
                ((p.x - p0.x) * dx + (p.y - p0.y) * dy) / len
            } else {
                0.0
            };
            line(palette, color_stops, extend, t)
        }
        Brush::RadialGradient {
            c0,
            r0,
            c1,
            r1,
            color_stops,
            extend,
        } => match radial_t(p, c0, r0, c1, r1) {
            Some(t) => line(palette, color_stops, extend, t),
            None => [0.0; 4],
        },
        Brush::SweepGradient {
            c0,
            start_angle,
            end_angle,
            color_stops,
            extend,
        } => {
            // Angles are clockwise in the font's y-up space.
            let ccw = libm::atan2f(p.y - c0.y, p.x - c0.x).to_degrees();
            let angle = wrap(360.0 - ccw, 360.0);
            let span = end_angle - start_angle;
            if span.abs() < f32::EPSILON {
                // Padded: the first colour before the angle, the last after.
                let t = if angle < start_angle { 0.0 } else { 1.0 };
                return match extend {
                    Extend::Pad => line(palette, color_stops, extend, t),
                    _ => [0.0; 4],
                };
            }
            line(palette, color_stops, extend, (angle - start_angle) / span)
        }
    }
}

/// The largest `t` whose circle (centre `c0 + t (c1 − c0)`, radius
/// `r0 + t (r1 − r0)`, not negative) passes through `p`.
fn radial_t(p: Point<f32>, c0: Point<f32>, r0: f32, c1: Point<f32>, r1: f32) -> Option<f32> {
    let (cdx, cdy, dr) = (c1.x - c0.x, c1.y - c0.y, r1 - r0);
    let (pdx, pdy) = (p.x - c0.x, p.y - c0.y);
    let a = cdx * cdx + cdy * cdy - dr * dr;
    let b = pdx * cdx + pdy * cdy + r0 * dr;
    let c = pdx * pdx + pdy * pdy - r0 * r0;
    let valid = |t: f32| r0 + t * dr >= 0.0;
    if a.abs() < 1e-6 {
        let t = c / (2.0 * b);
        return (b.abs() > 1e-6 && valid(t)).then_some(t);
    }
    let disc = b * b - a * c;
    if disc < 0.0 {
        return None;
    }
    let root = libm::sqrtf(disc);
    let (t1, t2) = ((b + root) / a, (b - root) / a);
    let (hi, lo) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
    [hi, lo].into_iter().find(|&t| valid(t))
}

/// `v` modulo `m`, in `0..m` (`f32::rem_euclid` is not in `core`).
fn wrap(v: f32, m: f32) -> f32 {
    let r = libm::fmodf(v, m);
    if r < 0.0 {
        r + m
    } else {
        r
    }
}

/// The colour line at `t` (stops are normalized to 0–1).
fn line(palette: &[ColorRecord], stops: &[ColorStop], extend: Extend, t: f32) -> Rgba {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return [0.0; 4];
    };
    let t = match extend {
        Extend::Repeat => wrap(t, 1.0),
        Extend::Reflect => {
            let m = wrap(t, 2.0);
            if m > 1.0 {
                2.0 - m
            } else {
                m
            }
        }
        _ => t,
    };
    let color = |s: &ColorStop| palette_color(palette, s.palette_index, s.alpha);
    if t <= first.offset {
        return color(first);
    }
    if t >= last.offset {
        return color(last);
    }
    for pair in stops.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if t <= b.offset {
            let span = b.offset - a.offset;
            let f = if span > 0.0 {
                (t - a.offset) / span
            } else {
                1.0
            };
            let (ca, cb) = (color(a), color(b));
            return core::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * f);
        }
    }
    color(last)
}

/// `src` composited onto `dst` by `mode` (premultiplied). Porter-Duff modes,
/// plus, screen and multiply are exact; other blend modes fall back to
/// source-over.
pub(super) fn composite(src: Rgba, dst: Rgba, mode: CompositeMode) -> Rgba {
    let (sa, da) = (src[3], dst[3]);
    let mix = |fs: f32, fd: f32| -> Rgba { core::array::from_fn(|i| src[i] * fs + dst[i] * fd) };
    match mode {
        CompositeMode::Clear => [0.0; 4],
        CompositeMode::Src => src,
        CompositeMode::Dest => dst,
        CompositeMode::DestOver => mix(1.0 - da, 1.0),
        CompositeMode::SrcIn => mix(da, 0.0),
        CompositeMode::DestIn => mix(0.0, sa),
        CompositeMode::SrcOut => mix(1.0 - da, 0.0),
        CompositeMode::DestOut => mix(0.0, 1.0 - sa),
        CompositeMode::SrcAtop => mix(da, 1.0 - sa),
        CompositeMode::DestAtop => mix(1.0 - da, sa),
        CompositeMode::Xor => mix(1.0 - da, 1.0 - sa),
        CompositeMode::Plus => core::array::from_fn(|i| (src[i] + dst[i]).min(1.0)),
        CompositeMode::Screen => core::array::from_fn(|i| src[i] + dst[i] - src[i] * dst[i]),
        CompositeMode::Multiply => {
            core::array::from_fn(|i| src[i] * dst[i] + src[i] * (1.0 - da) + dst[i] * (1.0 - sa))
        }
        _ => mix(1.0, 1.0 - sa),
    }
}
