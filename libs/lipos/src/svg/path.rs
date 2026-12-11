// SPDX-License-Identifier: MIT OR Apache-2.0
//! Path data (`d="M0 0 L10 10 …"`) as absolute segments, arcs turned into
//! cubic curves, and the basic shapes as paths.

extern crate alloc;
use alloc::vec::Vec;

/// A point in user space.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct P {
    pub x: f32,
    pub y: f32,
}

pub(crate) const fn p(x: f32, y: f32) -> P {
    P { x, y }
}

/// One step of a path, in absolute coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Seg {
    Move(P),
    Line(P),
    Quad(P, P),
    Cubic(P, P, P),
    Close,
}

/// The numbers of path data, with flags (`0`/`1` written without spaces in
/// arcs) read one character at a time when asked.
struct Nums<'a> {
    s: &'a [u8],
    i: usize,
}

impl Nums<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',')
        {
            self.i += 1;
        }
    }

    fn at_number(&mut self) -> bool {
        self.skip();
        matches!(self.s.get(self.i), Some(b'0'..=b'9' | b'-' | b'+' | b'.'))
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let f = match self.s.get(self.i)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.i += 1;
        Some(f)
    }

    fn num(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let s = self.s;
        let mut i = self.i;
        if matches!(s.get(i), Some(b'-' | b'+')) {
            i += 1;
        }
        let mut dot = false;
        while let Some(&c) = s.get(i) {
            match c {
                b'0'..=b'9' => i += 1,
                b'.' if !dot => {
                    dot = true;
                    i += 1;
                }
                _ => break,
            }
        }
        if matches!(s.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(s.get(j), Some(b'-' | b'+')) {
                j += 1;
            }
            if matches!(s.get(j), Some(b'0'..=b'9')) {
                i = j;
                while matches!(s.get(i), Some(b'0'..=b'9')) {
                    i += 1;
                }
            }
        }
        let text = core::str::from_utf8(&s[start..i]).ok()?;
        let n = text.parse().ok()?;
        self.i = i;
        Some(n)
    }

    fn pt(&mut self) -> Option<P> {
        Some(p(self.num()?, self.num()?))
    }
}

/// The segments of path data; stops at the first error, keeping what came
/// before (as browsers do).
pub(crate) fn parse(d: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut n = Nums {
        s: d.as_bytes(),
        i: 0,
    };
    let (mut cur, mut start) = (P::default(), P::default());
    // The last control point, for `S` and `T`.
    let mut last_ctrl: Option<(u8, P)> = None;
    let mut cmd = 0u8;
    loop {
        n.skip();
        let Some(&c) = n.s.get(n.i) else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            n.i += 1;
        } else if cmd == 0 || !n.at_number() {
            break;
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur } else { P::default() };
        let abs = |q: P| p(q.x + base.x, q.y + base.y);
        let step = (|| -> Option<()> {
            match cmd.to_ascii_uppercase() {
                b'M' => {
                    cur = abs(n.pt()?);
                    start = cur;
                    out.push(Seg::Move(cur));
                }
                b'L' => {
                    cur = abs(n.pt()?);
                    out.push(Seg::Line(cur));
                }
                b'H' => {
                    let x = n.num()?;
                    cur = p(if rel { cur.x + x } else { x }, cur.y);
                    out.push(Seg::Line(cur));
                }
                b'V' => {
                    let y = n.num()?;
                    cur = p(cur.x, if rel { cur.y + y } else { y });
                    out.push(Seg::Line(cur));
                }
                b'C' => {
                    let (a, b, e) = (abs(n.pt()?), abs(n.pt()?), abs(n.pt()?));
                    out.push(Seg::Cubic(a, b, e));
                    last_ctrl = Some((b'C', b));
                    cur = e;
                    return Some(());
                }
                b'S' => {
                    let a = match last_ctrl {
                        Some((b'C', c)) => p(2.0 * cur.x - c.x, 2.0 * cur.y - c.y),
                        _ => cur,
                    };
                    let (b, e) = (abs(n.pt()?), abs(n.pt()?));
                    out.push(Seg::Cubic(a, b, e));
                    last_ctrl = Some((b'C', b));
                    cur = e;
                    return Some(());
                }
                b'Q' => {
                    let (a, e) = (abs(n.pt()?), abs(n.pt()?));
                    out.push(Seg::Quad(a, e));
                    last_ctrl = Some((b'Q', a));
                    cur = e;
                    return Some(());
                }
                b'T' => {
                    let a = match last_ctrl {
                        Some((b'Q', c)) => p(2.0 * cur.x - c.x, 2.0 * cur.y - c.y),
                        _ => cur,
                    };
                    let e = abs(n.pt()?);
                    out.push(Seg::Quad(a, e));
                    last_ctrl = Some((b'Q', a));
                    cur = e;
                    return Some(());
                }
                b'A' => {
                    let (rx, ry, rot) = (n.num()?, n.num()?, n.num()?);
                    let (large, sweep) = (n.flag()?, n.flag()?);
                    let e = abs(n.pt()?);
                    arc(&mut out, cur, rx, ry, rot, large, sweep, e);
                    cur = e;
                }
                b'Z' => {
                    out.push(Seg::Close);
                    cur = start;
                }
                _ => return None,
            }
            last_ctrl = None;
            Some(())
        })();
        if step.is_none() {
            break;
        }
    }
    out
}

/// An elliptical arc from `a` to `b` as cubic curves (SVG 1.1, F.6).
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<Seg>, a: P, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, b: P) {
    use libm::{atan2f, ceilf, cosf, fabsf, sinf, sqrtf, tanf};
    let (mut rx, mut ry) = (fabsf(rx), fabsf(ry));
    if rx == 0.0 || ry == 0.0 || a == b {
        out.push(Seg::Line(b));
        return;
    }
    let phi = rot.to_radians();
    let (sp, cp) = (sinf(phi), cosf(phi));
    let (dx, dy) = ((a.x - b.x) / 2.0, (a.y - b.y) / 2.0);
    let (x1, y1) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let s = sqrtf(lambda);
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = sqrtf((num / den).max(0.0));
    if large == sweep {
        co = -co;
    }
    let (cx1, cy1) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (
        cp * cx1 - sp * cy1 + (a.x + b.x) / 2.0,
        sp * cx1 + cp * cy1 + (a.y + b.y) / 2.0,
    );
    let angle = |ux: f32, uy: f32| atan2f(uy, ux);
    let t1 = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let t2 = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let mut dt = t2 - t1;
    let tau = core::f32::consts::TAU;
    if sweep && dt < 0.0 {
        dt += tau;
    } else if !sweep && dt > 0.0 {
        dt -= tau;
    }
    let parts = ceilf(fabsf(dt) / (tau / 4.0)).max(1.0) as usize;
    let step = dt / parts as f32;
    let k = 4.0 / 3.0 * tanf(step / 4.0);
    let at = |t: f32| {
        let (x, y) = (rx * cosf(t), ry * sinf(t));
        p(cp * x - sp * y + cx, sp * x + cp * y + cy)
    };
    let deriv = |t: f32| {
        let (x, y) = (-rx * sinf(t), ry * cosf(t));
        p(cp * x - sp * y, sp * x + cp * y)
    };
    let mut t = t1;
    for i in 0..parts {
        let t_next = t1 + step * (i + 1) as f32;
        let (p0, p3) = (at(t), at(t_next));
        let (d0, d3) = (deriv(t), deriv(t_next));
        let c1 = p(p0.x + k * d0.x, p0.y + k * d0.y);
        let c2 = p(p3.x - k * d3.x, p3.y - k * d3.y);
        let end = if i + 1 == parts { b } else { p3 };
        out.push(Seg::Cubic(c1, c2, end));
        t = t_next;
    }
}

/// A rectangle, with corners rounded by `rx`/`ry` (clamped to half a side).
pub(crate) fn rect(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Vec<Seg> {
    let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
    if rx <= 0.0 || ry <= 0.0 {
        return alloc::vec![
            Seg::Move(p(x, y)),
            Seg::Line(p(x + w, y)),
            Seg::Line(p(x + w, y + h)),
            Seg::Line(p(x, y + h)),
            Seg::Close,
        ];
    }
    // κ: the cubic control distance of a quarter ellipse.
    let (kx, ky) = (rx * 0.552_284_8, ry * 0.552_284_8);
    let (r, b) = (x + w, y + h);
    alloc::vec![
        Seg::Move(p(x + rx, y)),
        Seg::Line(p(r - rx, y)),
        Seg::Cubic(p(r - rx + kx, y), p(r, y + ry - ky), p(r, y + ry)),
        Seg::Line(p(r, b - ry)),
        Seg::Cubic(p(r, b - ry + ky), p(r - rx + kx, b), p(r - rx, b)),
        Seg::Line(p(x + rx, b)),
        Seg::Cubic(p(x + rx - kx, b), p(x, b - ry + ky), p(x, b - ry)),
        Seg::Line(p(x, y + ry)),
        Seg::Cubic(p(x, y + ry - ky), p(x + rx - kx, y), p(x + rx, y)),
        Seg::Close,
    ]
}

/// An ellipse around `(cx, cy)`.
pub(crate) fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Seg> {
    rect(cx - rx, cy - ry, 2.0 * rx, 2.0 * ry, rx, ry)
}

/// `points="x,y x,y …"` as a path, closed for a polygon.
pub(crate) fn poly(points: &str, close: bool) -> Vec<Seg> {
    let mut n = Nums {
        s: points.as_bytes(),
        i: 0,
    };
    let mut out = Vec::new();
    while n.at_number() {
        let Some(q) = n.pt() else { break };
        out.push(if out.is_empty() {
            Seg::Move(q)
        } else {
            Seg::Line(q)
        });
    }
    if close && !out.is_empty() {
        out.push(Seg::Close);
    }
    out
}
