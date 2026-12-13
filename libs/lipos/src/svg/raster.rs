// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawing an [`SvgDoc`] into BGRA pixels: each shape's curves are
//! flattened to lines, its coverage accumulated (anti-aliased, non-zero
//! winding) and blended over what is below.

extern crate alloc;
use alloc::vec::Vec;

use ab_glyph_rasterizer::{point, Rasterizer};

use super::path::{p, Seg, P};
use super::style::{Affine, Fill};
use super::SvgDoc;

/// `doc` drawn into a `w × h` BGRA buffer (straight alpha), scaled to fit
/// and centred; every colour becomes `tint` (alpha kept) when given.
pub(crate) fn render(doc: &SvgDoc, w: u32, h: u32, tint: Option<[u8; 3]>) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut out = alloc::vec![0u8; w * h * 4];
    let (vx, vy, vw, vh) = doc.view;
    if w == 0 || h == 0 || vw <= 0.0 || vh <= 0.0 {
        return out;
    }
    let s = (w as f32 / vw).min(h as f32 / vh);
    let (tx, ty) = (
        (w as f32 - vw * s) / 2.0 - vx * s,
        (h as f32 - vh * s) / 2.0 - vy * s,
    );
    let view = Affine([s, 0.0, 0.0, s, tx, ty]);
    // Two spare columns: lines past the right edge end there, never in the
    // next row.
    let mut r = Rasterizer::new(w + 2, h);
    for shape in &doc.shapes {
        let t = view.then(shape.transform);
        let lines = flatten(&shape.segs, t);
        if let Some(rgb) = rgb(shape.fill, tint) {
            r.reset(w + 2, h);
            for contour in &lines {
                for pair in contour.points.windows(2) {
                    line(&mut r, w, pair[0], pair[1]);
                }
                if let (Some(&a), Some(&b)) = (contour.points.last(), contour.points.first()) {
                    line(&mut r, w, a, b);
                }
            }
            blend(&r, &mut out, w, rgb, shape.fill_alpha);
        }
        if let Some(rgb) = rgb(shape.stroke, tint) {
            let half = shape.stroke_width * t.mean_scale() / 2.0;
            if half > 0.0 {
                r.reset(w + 2, h);
                for contour in &lines {
                    stroke(&mut r, w, contour, half);
                }
                blend(&r, &mut out, w, rgb, shape.stroke_alpha);
            }
        }
    }
    out
}

fn rgb(fill: Fill, tint: Option<[u8; 3]>) -> Option<[u8; 3]> {
    match (fill, tint) {
        (Fill::None, _) => None,
        (_, Some(t)) => Some(t),
        (Fill::Rgb(r, g, b), None) => Some([r, g, b]),
        (Fill::Current, None) => Some([0, 0, 0]),
    }
}

/// A subpath as points in pixels.
struct Contour {
    points: Vec<P>,
    closed: bool,
}

/// `segs` under `t` as polylines; curves cut into pieces about 2 px long.
fn flatten(segs: &[Seg], t: Affine) -> Vec<Contour> {
    let mut out: Vec<Contour> = Vec::new();
    let mut cur = P::default();
    let start_at = |out: &mut Vec<Contour>, q: P| {
        out.push(Contour {
            points: alloc::vec![q],
            closed: false,
        })
    };
    for seg in segs {
        match *seg {
            Seg::Move(q) => {
                cur = t.apply(q);
                start_at(&mut out, cur);
            }
            Seg::Close => {
                if let Some(c) = out.last_mut() {
                    c.closed = true;
                    cur = c.points[0];
                }
                // Drawing after a close starts from its first point.
                start_at(&mut out, cur);
            }
            _ => {
                if out.is_empty() {
                    start_at(&mut out, cur);
                }
                let c = out.last_mut().map(|c| &mut c.points);
                let Some(pts) = c else { continue };
                match *seg {
                    Seg::Line(q) => pts.push(t.apply(q)),
                    Seg::Quad(a, b) => {
                        let (a, b) = (t.apply(a), t.apply(b));
                        let n = pieces(&[cur, a, b]);
                        for i in 1..=n {
                            let u = i as f32 / n as f32;
                            let v = 1.0 - u;
                            pts.push(p(
                                v * v * cur.x + 2.0 * v * u * a.x + u * u * b.x,
                                v * v * cur.y + 2.0 * v * u * a.y + u * u * b.y,
                            ));
                        }
                    }
                    Seg::Cubic(a, b, e) => {
                        let (a, b, e) = (t.apply(a), t.apply(b), t.apply(e));
                        let n = pieces(&[cur, a, b, e]);
                        for i in 1..=n {
                            let u = i as f32 / n as f32;
                            let v = 1.0 - u;
                            let (k0, k1, k2, k3) =
                                (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
                            pts.push(p(
                                k0 * cur.x + k1 * a.x + k2 * b.x + k3 * e.x,
                                k0 * cur.y + k1 * a.y + k2 * b.y + k3 * e.y,
                            ));
                        }
                    }
                    _ => {}
                }
                cur = *pts.last().unwrap_or(&cur);
            }
        }
    }
    out.retain(|c| c.points.len() > 1);
    out
}

/// How many lines a curve with these control points becomes.
fn pieces(ctrl: &[P]) -> usize {
    let len: f32 = ctrl
        .windows(2)
        .map(|w| libm::hypotf(w[1].x - w[0].x, w[1].y - w[0].y))
        .sum();
    ((len / 2.0) as usize).clamp(2, 128)
}

/// Add the line `a`–`b`, its parts left of the canvas moved onto x = 0 and
/// right of it onto x = w + 1, so coverage stays in its own row.
fn line(r: &mut Rasterizer, w: usize, a: P, b: P) {
    let right = (w + 1) as f32;
    let mut cuts = alloc::vec![0.0f32, 1.0];
    for x in [0.0, right] {
        if (a.x - x) * (b.x - x) < 0.0 {
            cuts.push((x - a.x) / (b.x - a.x));
        }
    }
    cuts.sort_by(f32::total_cmp);
    let at = |u: f32| p(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u);
    for pair in cuts.windows(2) {
        let (q0, q1) = (at(pair[0]), at(pair[1]));
        r.draw_line(
            point(q0.x.clamp(0.0, right), q0.y),
            point(q1.x.clamp(0.0, right), q1.y),
        );
    }
}

/// Add `poly` (a closed polygon) wound the positive way, so that
/// overlapping pieces of one stroke add up instead of cancelling.
fn positive(r: &mut Rasterizer, w: usize, poly: &[P]) {
    let area: f32 = poly
        .iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if area >= 0.0 {
            line(r, w, a, b);
        } else {
            line(r, w, b, a);
        }
    }
}

/// A stroke of half-width `half` along `c`: a quad per line and a disc
/// at each point (round joins and caps).
fn stroke(r: &mut Rasterizer, w: usize, c: &Contour, half: f32) {
    let mut pts = c.points.clone();
    if c.closed {
        pts.push(pts[0]);
    }
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = libm::hypotf(b.x - a.x, b.y - a.y);
        if len <= f32::EPSILON {
            continue;
        }
        let (nx, ny) = (-(b.y - a.y) / len * half, (b.x - a.x) / len * half);
        positive(
            r,
            w,
            &[
                p(a.x + nx, a.y + ny),
                p(b.x + nx, b.y + ny),
                p(b.x - nx, b.y - ny),
                p(a.x - nx, a.y - ny),
            ],
        );
    }
    let sides = ((half * 2.0) as usize).clamp(8, 32);
    for q in &c.points {
        let disc: Vec<P> = (0..sides)
            .map(|i| {
                let t = i as f32 / sides as f32 * core::f32::consts::TAU;
                p(q.x + half * libm::cosf(t), q.y + half * libm::sinf(t))
            })
            .collect();
        positive(r, w, &disc);
    }
}

/// `rgb` at the coverage in `r` times `alpha`, over `out`.
fn blend(r: &Rasterizer, out: &mut [u8], w: usize, rgb: [u8; 3], alpha: f32) {
    let src = [rgb[2], rgb[1], rgb[0]];
    r.for_each_pixel_2d(|x, y, cov| {
        let x = x as usize;
        if x >= w {
            return;
        }
        let sa = cov.min(1.0) * alpha;
        if sa <= 0.0 {
            return;
        }
        let at = (y as usize * w + x) * 4;
        let px = &mut out[at..at + 4];
        let da = f32::from(px[3]) / 255.0;
        let oa = sa + da * (1.0 - sa);
        for (i, s) in src.iter().enumerate() {
            let c = (f32::from(*s) * sa + f32::from(px[i]) * da * (1.0 - sa)) / oa;
            px[i] = (c + 0.5) as u8;
        }
        px[3] = (oa * 255.0 + 0.5) as u8;
    });
}
