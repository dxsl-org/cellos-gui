// SPDX-License-Identifier: MIT OR Apache-2.0
//! Attribute values: colours, transforms, lengths.

use super::path::{p, P};

/// A paint: a colour, or the colour the widget is tinted with (black when
/// it is not) for `currentColor`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fill {
    None,
    Rgb(u8, u8, u8),
    Current,
}

/// An affine transform `[a b c d e f]`: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Affine(pub [f32; 6]);

impl Affine {
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// `self` after `inner`: `self.apply(inner.apply(q))`.
    pub fn then(self, inner: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Affine([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }

    pub fn apply(self, q: P) -> P {
        let [a, b, c, d, e, f] = self.0;
        p(a * q.x + c * q.y + e, b * q.x + d * q.y + f)
    }

    /// How much lengths grow on average (for stroke widths).
    pub fn scale(self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        libm::sqrtf(libm::fabsf(a * d - b * c))
    }
}

/// The numbers in `s`, separated by spaces or commas.
pub(crate) fn numbers(s: &str) -> impl Iterator<Item = f32> + '_ {
    s.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .filter_map(length)
}

/// A number, a length in px (`12px`), or `none`: units other than px are
/// read as px.
pub(crate) fn length(s: &str) -> Option<f32> {
    let s = s.trim();
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(s.len());
    s[..end].parse().ok()
}

/// `transform="translate(1 2) rotate(30) …"`; `None` for anything else.
pub(crate) fn transform(s: &str) -> Option<Affine> {
    let mut t = Affine::IDENTITY;
    let mut rest = s.trim();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let close = rest.find(')')?;
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let v: alloc::vec::Vec<f32> = numbers(&rest[open + 1..close]).collect();
        let step = match (name, v.as_slice()) {
            ("matrix", &[a, b, c, d, e, f]) => Affine([a, b, c, d, e, f]),
            ("translate", &[x]) => Affine([1.0, 0.0, 0.0, 1.0, x, 0.0]),
            ("translate", &[x, y]) => Affine([1.0, 0.0, 0.0, 1.0, x, y]),
            ("scale", &[s]) => Affine([s, 0.0, 0.0, s, 0.0, 0.0]),
            ("scale", &[x, y]) => Affine([x, 0.0, 0.0, y, 0.0, 0.0]),
            ("rotate", &[deg, ref around @ ..]) if around.is_empty() || around.len() == 2 => {
                let r = deg.to_radians();
                let (s, c) = (libm::sinf(r), libm::cosf(r));
                let rot = Affine([c, s, -s, c, 0.0, 0.0]);
                match *around {
                    [x, y] => Affine([1.0, 0.0, 0.0, 1.0, x, y])
                        .then(rot)
                        .then(Affine([1.0, 0.0, 0.0, 1.0, -x, -y])),
                    _ => rot,
                }
            }
            ("skewX", &[deg]) => Affine([1.0, 0.0, libm::tanf(deg.to_radians()), 1.0, 0.0, 0.0]),
            ("skewY", &[deg]) => Affine([1.0, libm::tanf(deg.to_radians()), 0.0, 1.0, 0.0, 0.0]),
            _ => return None,
        };
        t = t.then(step);
        rest = rest[close + 1..].trim();
    }
    Some(t)
}

/// A colour: `none`, `currentColor`, `#rgb`, `#rrggbb`, `rgb(r, g, b)` or
/// a common name. `None` for gradients (`url(#..)`) and the unknown.
pub(crate) fn color(s: &str) -> Option<Fill> {
    let s = s.trim();
    let hex = |h: &str| u8::from_str_radix(h, 16).ok();
    if let Some(h) = s.strip_prefix('#') {
        return match h.len() {
            3 | 4 => {
                let d = |i: usize| hex(&h[i..i + 1]).map(|v| v * 17);
                Some(Fill::Rgb(d(0)?, d(1)?, d(2)?))
            }
            6 | 8 => Some(Fill::Rgb(hex(&h[0..2])?, hex(&h[2..4])?, hex(&h[4..6])?)),
            _ => None,
        };
    }
    if let Some(args) = s.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let mut v = args.split(',').map(|t| {
            let t = t.trim();
            match t.strip_suffix('%') {
                Some(pc) => pc.parse::<f32>().ok().map(|f| (f * 2.55) as u8),
                None => t.parse::<f32>().ok().map(|f| f.clamp(0.0, 255.0) as u8),
            }
        });
        return Some(Fill::Rgb(v.next()??, v.next()??, v.next()??));
    }
    Some(match s {
        "none" | "transparent" => Fill::None,
        "currentColor" => Fill::Current,
        "black" => Fill::Rgb(0, 0, 0),
        "white" => Fill::Rgb(255, 255, 255),
        "red" => Fill::Rgb(255, 0, 0),
        "green" => Fill::Rgb(0, 128, 0),
        "lime" => Fill::Rgb(0, 255, 0),
        "blue" => Fill::Rgb(0, 0, 255),
        "yellow" => Fill::Rgb(255, 255, 0),
        "orange" => Fill::Rgb(255, 165, 0),
        "purple" => Fill::Rgb(128, 0, 128),
        "gray" | "grey" => Fill::Rgb(128, 128, 128),
        "silver" => Fill::Rgb(192, 192, 192),
        "navy" => Fill::Rgb(0, 0, 128),
        "teal" => Fill::Rgb(0, 128, 128),
        "maroon" => Fill::Rgb(128, 0, 0),
        _ => return None,
    })
}
