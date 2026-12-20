// SPDX-License-Identifier: MIT OR Apache-2.0
//! Adaptive curve flattening and stroke outline expansion shared by both the
//! CPU and GPU path renderers.

extern crate alloc;
use alloc::vec::Vec;

use super::path::{LineCap, LineJoin, PathCmd, StrokeStyle};
use crate::layout::Point;

/// Hard cap on total flattened segments per path (bounds untrusted inputs).
const MAX_SEGMENTS: usize = 32_768;
/// Maximum recursive subdivision depth for Bezier curves.
const MAX_SUBDIV_DEPTH: u8 = 10;

/// One flattened subpath polyline.
#[derive(Clone, Debug)]
pub struct PathContour {
    /// Vertices along the polyline.
    pub points: Vec<Point>,
    /// Whether the subpath was explicitly closed.
    pub closed: bool,
}

/// Flatten `cmds` into polylines within `tolerance` pixels of the true curves.
pub fn flatten_path(cmds: &[PathCmd], tolerance: f32) -> Vec<PathContour> {
    let tol = tolerance.max(0.1);
    let mut contours: Vec<PathContour> = Vec::new();
    let mut cur = Point::new(0.0, 0.0);
    let mut total_segs = 0usize;

    for &cmd in cmds {
        if total_segs >= MAX_SEGMENTS {
            break;
        }
        match cmd {
            PathCmd::MoveTo(p) => {
                if !finite(p) {
                    continue;
                }
                cur = p;
                contours.push(PathContour {
                    points: alloc::vec![p],
                    closed: false,
                });
            }
            PathCmd::LineTo(p) => {
                if !finite(p) {
                    continue;
                }
                ensure_contour(&mut contours, cur);
                let pts = &mut contours.last_mut().unwrap().points;
                if dist2(cur, p) > 1e-6 {
                    pts.push(p);
                    total_segs += 1;
                    cur = p;
                }
            }
            PathCmd::QuadTo(c, e) => {
                if !finite(c) || !finite(e) {
                    continue;
                }
                ensure_contour(&mut contours, cur);
                let pts = &mut contours.last_mut().unwrap().points;
                flatten_quad(cur, c, e, tol, 0, pts, &mut total_segs);
                cur = e;
            }
            PathCmd::CubicTo(c1, c2, e) => {
                if !finite(c1) || !finite(c2) || !finite(e) {
                    continue;
                }
                ensure_contour(&mut contours, cur);
                let pts = &mut contours.last_mut().unwrap().points;
                flatten_cubic(cur, c1, c2, e, tol, 0, pts, &mut total_segs);
                cur = e;
            }
            PathCmd::Close => {
                if let Some(c) = contours.last_mut() {
                    c.closed = true;
                    if let Some(&first) = c.points.first() {
                        cur = first;
                    }
                }
            }
        }
    }
    contours.retain(|c| c.points.len() >= 2);
    contours
}

/// Convert `contours` into directed non-horizontal edges `[x0, y0, x1, y1]`
/// suitable for analytic winding coverage (implicitly closing open contours).
pub fn contour_edges(contours: &[PathContour]) -> Vec<[f32; 4]> {
    let mut edges = Vec::new();
    for c in contours {
        if c.points.len() < 2 {
            continue;
        }
        for pair in c.points.windows(2) {
            push_edge(&mut edges, pair[0], pair[1]);
        }
        let last = *c.points.last().unwrap();
        let first = c.points[0];
        push_edge(&mut edges, last, first);
    }
    edges
}

fn push_edge(edges: &mut Vec<[f32; 4]>, a: Point, b: Point) {
    if a.y != b.y && finite(a) && finite(b) {
        edges.push([a.x, a.y, b.x, b.y]);
    }
}

/// Expand stroked `contours` with `style` into closed positive-winding filled
/// contours (for `FillRule::NonZero`).
pub fn expand_stroke(contours: &[PathContour], style: &StrokeStyle) -> Vec<PathContour> {
    if !style.width.is_finite() || style.width <= 0.0 {
        return Vec::new();
    }
    let half = style.width * 0.5;
    let miter_limit = match style.join {
        LineJoin::Miter(l) if l.is_finite() => l.max(1.0),
        _ => 4.0,
    };
    let mut out = Vec::new();

    for c in contours {
        let mut pts: Vec<Point> = Vec::with_capacity(c.points.len());
        for &p in &c.points {
            if pts.last().is_none_or(|&prev| dist2(prev, p) > 1e-6) {
                pts.push(p);
            }
        }
        if c.closed && pts.len() > 2 && dist2(pts[0], *pts.last().unwrap()) <= 1e-6 {
            pts.pop();
        }
        if pts.len() < 2 {
            continue;
        }

        let seg_count = if c.closed { pts.len() } else { pts.len() - 1 };
        let mut normals = Vec::with_capacity(seg_count);
        for i in 0..seg_count {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let len = libm::hypotf(dx, dy);
            if len <= 1e-6 {
                normals.push(Point::new(0.0, 0.0));
                continue;
            }
            let n = Point::new(-dy / len * half, dx / len * half);
            normals.push(n);
            // Emit one positive-winding quad per segment.
            push_positive_poly(
                &mut out,
                alloc::vec![
                    Point::new(a.x + n.x, a.y + n.y),
                    Point::new(b.x + n.x, b.y + n.y),
                    Point::new(b.x - n.x, b.y - n.y),
                    Point::new(a.x - n.x, a.y - n.y),
                ],
            );
        }

        // Joins between adjacent segments.
        let join_start = if c.closed { 0 } else { 1 };
        let join_end = if c.closed { pts.len() } else { pts.len() - 1 };
        for (i, &vertex) in pts.iter().enumerate().take(join_end).skip(join_start) {
            let prev_seg = if i == 0 { seg_count - 1 } else { i - 1 };
            let next_seg = i % seg_count;
            let n0 = normals[prev_seg];
            let n1 = normals[next_seg];
            if (n0.x == 0.0 && n0.y == 0.0) || (n1.x == 0.0 && n1.y == 0.0) {
                continue;
            }
            match style.join {
                LineJoin::Round => push_disc(&mut out, vertex, half),
                LineJoin::Bevel => {
                    emit_bevel(&mut out, vertex, n0, n1);
                }
                LineJoin::Miter(_) => {
                    emit_miter(&mut out, vertex, n0, n1, half, miter_limit);
                }
            }
        }

        // Caps on open subpaths.
        if !c.closed {
            let first_n = normals[0];
            let last_n = normals[seg_count - 1];
            match style.cap {
                LineCap::Butt => {}
                LineCap::Round => {
                    push_disc(&mut out, pts[0], half);
                    push_disc(&mut out, pts[pts.len() - 1], half);
                }
                LineCap::Square => {
                    // Extend backwards from pts[0] along -tangent, forwards from end along +tangent.
                    let t0 = Point::new(first_n.y, -first_n.x);
                    push_cap_square(&mut out, pts[0], first_n, Point::new(-t0.x, -t0.y));
                    let t1 = Point::new(last_n.y, -last_n.x);
                    push_cap_square(&mut out, pts[pts.len() - 1], last_n, t1);
                }
            }
        }
    }
    out
}

fn emit_bevel(out: &mut Vec<PathContour>, v: Point, n0: Point, n1: Point) {
    let cross = n0.x * n1.y - n0.y * n1.x;
    let sign = if cross >= 0.0 { 1.0 } else { -1.0 };
    let p0 = Point::new(v.x + sign * n0.x, v.y + sign * n0.y);
    let p1 = Point::new(v.x + sign * n1.x, v.y + sign * n1.y);
    push_positive_poly(out, alloc::vec![v, p0, p1]);
}

fn emit_miter(out: &mut Vec<PathContour>, v: Point, n0: Point, n1: Point, half: f32, limit: f32) {
    let cross = n0.x * n1.y - n0.y * n1.x;
    let sign = if cross >= 0.0 { 1.0 } else { -1.0 };
    let a = Point::new(sign * n0.x, sign * n0.y);
    let b = Point::new(sign * n1.x, sign * n1.y);
    let bis = Point::new(a.x + b.x, a.y + b.y);
    let denom = a.x * bis.x + a.y * bis.y;
    let half2 = half * half;
    if denom <= 1e-6 {
        emit_bevel(out, v, n0, n1);
        return;
    }
    let scale = half2 / denom;
    let tip = Point::new(v.x + bis.x * scale, v.y + bis.y * scale);
    let miter_len = libm::hypotf(tip.x - v.x, tip.y - v.y);
    if miter_len > limit * half {
        emit_bevel(out, v, n0, n1);
    } else {
        push_positive_poly(
            out,
            alloc::vec![
                v,
                Point::new(v.x + a.x, v.y + a.y),
                tip,
                Point::new(v.x + b.x, v.y + b.y),
            ],
        );
    }
}

fn push_cap_square(out: &mut Vec<PathContour>, p: Point, n: Point, ext: Point) {
    push_positive_poly(
        out,
        alloc::vec![
            Point::new(p.x + n.x, p.y + n.y),
            Point::new(p.x + n.x + ext.x, p.y + n.y + ext.y),
            Point::new(p.x - n.x + ext.x, p.y - n.y + ext.y),
            Point::new(p.x - n.x, p.y - n.y),
        ],
    );
}

fn push_disc(out: &mut Vec<PathContour>, center: Point, radius: f32) {
    let sides = ((radius * 2.5) as usize).clamp(8, 32);
    let pts: Vec<Point> = (0..sides)
        .map(|i| {
            let a = (i as f32 / sides as f32) * core::f32::consts::TAU;
            Point::new(
                center.x + radius * libm::cosf(a),
                center.y + radius * libm::sinf(a),
            )
        })
        .collect();
    push_positive_poly(out, pts);
}

fn push_positive_poly(out: &mut Vec<PathContour>, mut pts: Vec<Point>) {
    if pts.len() < 3 {
        return;
    }
    let area: f32 = pts
        .iter()
        .zip(pts.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if area < 0.0 {
        pts.reverse();
    }
    out.push(PathContour {
        points: pts,
        closed: true,
    });
}

fn ensure_contour(contours: &mut Vec<PathContour>, cur: Point) {
    if contours.is_empty() {
        contours.push(PathContour {
            points: alloc::vec![cur],
            closed: false,
        });
    }
}

fn flatten_quad(
    p0: Point,
    p1: Point,
    p2: Point,
    tol: f32,
    depth: u8,
    out: &mut Vec<Point>,
    total: &mut usize,
) {
    if *total >= MAX_SEGMENTS {
        return;
    }
    let mx = 0.5 * (p0.x + p2.x) - p1.x;
    let my = 0.5 * (p0.y + p2.y) - p1.y;
    if depth >= MAX_SUBDIV_DEPTH || (mx * mx + my * my) <= tol * tol * 4.0 {
        out.push(p2);
        *total += 1;
        return;
    }
    let q0 = mid(p0, p1);
    let q1 = mid(p1, p2);
    let r = mid(q0, q1);
    flatten_quad(p0, q0, r, tol, depth + 1, out, total);
    flatten_quad(r, q1, p2, tol, depth + 1, out, total);
}

#[allow(clippy::too_many_arguments)]
fn flatten_cubic(
    p0: Point,
    p1: Point,
    p2: Point,
    p3: Point,
    tol: f32,
    depth: u8,
    out: &mut Vec<Point>,
    total: &mut usize,
) {
    if *total >= MAX_SEGMENTS {
        return;
    }
    let d1 = point_line_dist2(p1, p0, p3);
    let d2 = point_line_dist2(p2, p0, p3);
    if depth >= MAX_SUBDIV_DEPTH || d1.max(d2) <= tol * tol {
        out.push(p3);
        *total += 1;
        return;
    }
    let m01 = mid(p0, p1);
    let m12 = mid(p1, p2);
    let m23 = mid(p2, p3);
    let q0 = mid(m01, m12);
    let q1 = mid(m12, m23);
    let r = mid(q0, q1);
    flatten_cubic(p0, m01, q0, r, tol, depth + 1, out, total);
    flatten_cubic(r, q1, m23, p3, tol, depth + 1, out, total);
}

fn mid(a: Point, b: Point) -> Point {
    Point::new(0.5 * (a.x + b.x), 0.5 * (a.y + b.y))
}

fn dist2(a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    dx * dx + dy * dy
}

fn point_line_dist2(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-8 {
        return dist2(p, a);
    }
    let cross = (p.x - a.x) * dy - (p.y - a.y) * dx;
    (cross * cross) / len2
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}
