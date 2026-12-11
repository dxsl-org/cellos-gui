// SPDX-License-Identifier: MIT OR Apache-2.0
//! A flat SVG subset for icons (feature `svg`): `svg`, `g`, `path`, `rect`,
//! `circle`, `ellipse`, `line`, `polyline`, `polygon`; solid fills and
//! strokes with opacities; transforms. Everything else (text, images,
//! `use`, gradients, filters, masks, clip paths, CSS rules) is skipped and
//! named in [`SvgDoc::skipped`].

extern crate alloc;
use alloc::{string::String, vec::Vec};

mod path;
mod raster;
mod style;
mod xml;

use path::Seg;
pub(crate) use raster::render;
use style::{Affine, Fill};

/// One painted shape.
#[derive(Clone, Debug)]
pub(crate) struct Shape {
    segs: Vec<Seg>,
    fill: Fill,
    fill_alpha: f32,
    stroke: Fill,
    stroke_alpha: f32,
    stroke_width: f32,
    transform: Affine,
}

/// A parsed SVG: its view box, natural size and shapes.
#[derive(Clone, Debug, Default)]
pub(crate) struct SvgDoc {
    /// `viewBox`: x, y, width, height.
    view: (f32, f32, f32, f32),
    /// `width`, `height` (or the view box size).
    pub size: (f32, f32),
    shapes: Vec<Shape>,
    /// Elements and features skipped, each named once.
    pub skipped: Vec<String>,
}

/// What a group passes on to its children.
#[derive(Clone)]
struct Inherited {
    fill: Fill,
    fill_opacity: f32,
    stroke: Fill,
    stroke_opacity: f32,
    stroke_width: f32,
    opacity: f32,
    transform: Affine,
}

/// Containers whose content is never drawn.
const HIDDEN: &[&str] = &[
    "defs",
    "title",
    "desc",
    "metadata",
    "symbol",
    "clipPath",
    "mask",
    "linearGradient",
    "radialGradient",
    "pattern",
    "filter",
    "style",
    "script",
    "text",
    "marker",
    "foreignObject",
];
/// Skipped elements worth naming (the rest of [`HIDDEN`] is only decoration).
const NAMED: &[&str] = &[
    "clipPath",
    "mask",
    "linearGradient",
    "radialGradient",
    "pattern",
    "filter",
    "style",
    "text",
    "image",
    "use",
    "foreignObject",
    "marker",
];

impl SvgDoc {
    fn skip(&mut self, what: &str) {
        if !self.skipped.iter().any(|s| s == what) {
            self.skipped.push(String::from(what));
        }
    }

    fn paint(&mut self, value: &str) -> Option<Fill> {
        let c = style::color(value);
        if c.is_none() && value.trim_start().starts_with("url(") {
            self.skip("gradient or pattern paint");
            return Some(Fill::None);
        }
        c
    }

    /// The state of an element: `parent` with this element's attributes.
    fn apply(&mut self, parent: &Inherited, attrs: &str) -> Option<Inherited> {
        let mut s = parent.clone();
        for (k, v) in xml::attrs(attrs) {
            match k {
                "fill" => s.fill = self.paint(v).unwrap_or(s.fill),
                "stroke" => s.stroke = self.paint(v).unwrap_or(s.stroke),
                "fill-opacity" => s.fill_opacity = style::length(v).unwrap_or(1.0).clamp(0.0, 1.0),
                "stroke-opacity" => {
                    s.stroke_opacity = style::length(v).unwrap_or(1.0).clamp(0.0, 1.0)
                }
                "opacity" => s.opacity *= style::length(v).unwrap_or(1.0).clamp(0.0, 1.0),
                "stroke-width" => s.stroke_width = style::length(v).unwrap_or(1.0).max(0.0),
                "transform" => match style::transform(v) {
                    Some(t) => s.transform = s.transform.then(t),
                    None => self.skip("transform"),
                },
                "display" if v.trim() == "none" => return None,
                "visibility" if v.trim() == "hidden" => return None,
                _ => {}
            }
        }
        Some(s)
    }

    fn shape(&mut self, name: &str, attrs: &str, s: &Inherited) {
        let num = |k| xml::attr(attrs, k).and_then(style::length).unwrap_or(0.0);
        let segs = match name {
            "path" => path::parse(xml::attr(attrs, "d").unwrap_or("")),
            "rect" => {
                let (rx, ry) = (xml::attr(attrs, "rx"), xml::attr(attrs, "ry"));
                let rx = rx.or(ry).and_then(style::length).unwrap_or(0.0);
                let ry = ry.and_then(style::length).unwrap_or(rx);
                path::rect(num("x"), num("y"), num("width"), num("height"), rx, ry)
            }
            "circle" => path::ellipse(num("cx"), num("cy"), num("r"), num("r")),
            "ellipse" => path::ellipse(num("cx"), num("cy"), num("rx"), num("ry")),
            "line" => alloc::vec![
                Seg::Move(path::p(num("x1"), num("y1"))),
                Seg::Line(path::p(num("x2"), num("y2"))),
            ],
            "polyline" | "polygon" => {
                path::poly(xml::attr(attrs, "points").unwrap_or(""), name == "polygon")
            }
            _ => return,
        };
        // Lines have no inside to fill.
        let fill = if name == "line" { Fill::None } else { s.fill };
        self.shapes.push(Shape {
            segs,
            fill,
            fill_alpha: s.fill_opacity * s.opacity,
            stroke: s.stroke,
            stroke_alpha: s.stroke_opacity * s.opacity,
            stroke_width: s.stroke_width,
            transform: s.transform,
        });
    }
}

/// Parse `src`; never fails: what cannot be read is left out.
pub(crate) fn parse(src: &str) -> SvgDoc {
    let mut doc = SvgDoc::default();
    let root = Inherited {
        fill: Fill::Rgb(0, 0, 0),
        fill_opacity: 1.0,
        stroke: Fill::None,
        stroke_opacity: 1.0,
        stroke_width: 1.0,
        opacity: 1.0,
        transform: Affine::IDENTITY,
    };
    // One entry per open element; `None` for a hidden one.
    let mut stack: Vec<Option<Inherited>> = Vec::new();
    let mut seen_root = false;
    for tag in xml::tags(src) {
        let (name, attrs, empty) = match tag {
            xml::Tag::End => {
                stack.pop();
                continue;
            }
            xml::Tag::Start { name, attrs, empty } => (name, attrs, empty),
        };
        let parent = match stack.last() {
            Some(Some(s)) => s.clone(),
            Some(None) => {
                if !empty {
                    stack.push(None);
                }
                continue;
            }
            None => root.clone(),
        };
        let hidden = HIDDEN.contains(&name) || NAMED.contains(&name);
        if NAMED.contains(&name) {
            doc.skip(name);
        }
        let state = if hidden {
            None
        } else {
            doc.apply(&parent, attrs)
        };
        if name == "svg" && !seen_root {
            seen_root = true;
            let (w, h) = (xml::attr(attrs, "width"), xml::attr(attrs, "height"));
            let view: Vec<f32> = xml::attr(attrs, "viewBox")
                .map(|v| style::numbers(v).collect())
                .unwrap_or_default();
            let (w, h) = (w.and_then(style::length), h.and_then(style::length));
            doc.view = match view.as_slice() {
                &[x, y, vw, vh] if vw > 0.0 && vh > 0.0 => (x, y, vw, vh),
                _ => (0.0, 0.0, w.unwrap_or(24.0), h.unwrap_or(24.0)),
            };
            doc.size = (w.unwrap_or(doc.view.2), h.unwrap_or(doc.view.3));
        } else if let Some(s) = &state {
            doc.shape(name, attrs, s);
        }
        if !empty {
            stack.push(state);
        }
    }
    doc
}

#[cfg(test)]
#[path = "svg_tests.rs"]
mod tests;
