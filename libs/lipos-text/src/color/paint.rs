// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! `COLR` glyphs painted on the CPU: clips are coverage masks rasterized from
//! glyph outlines (and boxes) under the current transform, fills write a
//! brush through the clip into the top layer, layers composite down by their
//! mode.

use alloc::vec;
use alloc::vec::Vec;

use ab_glyph_rasterizer::{point, Point as RPoint, Rasterizer};
use harfrust::Font;
use read_fonts::model::glyph::color::{Brush, ColorGlyph, CompositeMode, PaintSink};
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use read_fonts::tables::cpal::ColorRecord;
use read_fonts::types::{BoundingBox, GlyphId, Matrix, Point};

use super::brush::{color_at, composite, Rgba};
use super::{to_bgra, ColorImage, MAX_SIDE};

/// Nested clips and layers deeper than this are ignored (a hostile font).
const MAX_DEPTH: usize = 64;
/// Layers stacked at once (each is a full canvas of floats).
const MAX_LAYERS: usize = 8;
/// Whole-canvas pixel operations (clips, fills, composites) one glyph may
/// cost; past it the glyph is not drawn (a hostile paint graph).
const BUDGET: usize = 1 << 24;
/// Kinds of push, indexing `Painter::skipped`.
const TRANSFORM: usize = 0;
const CLIP: usize = 1;
const LAYER: usize = 2;
/// Path coordinates past this many pixels fail the glyph: font transforms can
/// scale by ~32767 per level, which would stall the rasterizer.
const MAX_COORD: f32 = 16.0 * MAX_SIDE as f32;

pub(super) fn render(face: &Font, glyph: &ColorGlyph<'_>, px: f32) -> Option<ColorImage> {
    let extents = glyph.extents().ok()?;
    let scale = px / f32::from(face.units_per_em().max(1));
    // Pixel box of the ink, y down: font (x, y) → (x·s − left, −y·s − top).
    let left = libm::floorf(extents.x_bearing * scale);
    let top = libm::floorf(-extents.y_bearing * scale);
    let right = libm::ceilf((extents.x_bearing + extents.width) * scale);
    let bottom = libm::ceilf((extents.height - extents.y_bearing) * scale);
    let (w, h) = ((right - left) as i64, (bottom - top) as i64);
    if w <= 0 || h <= 0 || w > i64::from(MAX_SIDE) || h > i64::from(MAX_SIDE) {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let base = Matrix {
        xx: scale,
        yx: 0.0,
        xy: 0.0,
        yy: -scale,
        dx: -left,
        dy: -top,
    };
    let palette = face.palettes().get(0).map_or(&[][..], |p| p.colors());
    let mut painter = Painter {
        face,
        palette,
        w,
        h,
        transforms: vec![base],
        clips: Vec::new(),
        layers: vec![(vec![[0.0; 4]; w * h], CompositeMode::SrcOver)],
        skipped: [0; 3],
        budget: BUDGET,
        failed: false,
    };
    glyph.paint(&mut painter).ok()?;
    if painter.failed {
        return None;
    }
    let (pixels, _) = painter.layers.swap_remove(0);
    Some(ColorImage {
        left: left as i32,
        top: top as i32,
        width: w as u32,
        height: h as u32,
        bgra: to_bgra(&pixels),
    })
}

struct Painter<'a> {
    face: &'a Font,
    palette: &'a [ColorRecord],
    w: usize,
    h: usize,
    /// Font units → pixels; the last is current.
    transforms: Vec<Matrix<f32>>,
    /// Coverage masks (0–1), each already intersected with the one below.
    clips: Vec<Vec<f32>>,
    layers: Vec<(Vec<Rgba>, CompositeMode)>,
    /// Transform, clip and layer pushes ignored past the limits, so their
    /// pops are ignored too (each kind pops in reverse order of its pushes).
    skipped: [usize; 3],
    /// Pixel operations left.
    budget: usize,
    /// Over budget or out of range: the glyph is not drawn, later callbacks
    /// do nothing.
    failed: bool,
}

impl Painter<'_> {
    fn current(&self) -> Matrix<f32> {
        *self
            .transforms
            .last()
            .expect("the base transform is never popped")
    }

    /// Takes one whole-canvas operation from the budget; `false` (and the
    /// glyph fails) when it is spent.
    fn spend(&mut self) -> bool {
        let cost = self.w * self.h;
        if !self.failed && self.budget >= cost {
            self.budget -= cost;
            return true;
        }
        self.failed = true;
        false
    }

    /// Whether a push of `kind` is ignored; counts it if so.
    fn skip(&mut self, kind: usize, extra: bool) -> bool {
        let deep = self.clips.len() + self.layers.len() + self.transforms.len() > MAX_DEPTH;
        if deep || extra {
            self.skipped[kind] += 1;
        }
        deep || extra
    }

    /// Whether this pop matches an ignored push of `kind`; uncounts it if so.
    fn unskip(&mut self, kind: usize) -> bool {
        let skipped = self.skipped[kind] > 0;
        if skipped {
            self.skipped[kind] -= 1;
        }
        skipped
    }

    fn push_mask(&mut self, mut mask: Vec<f32>) {
        if let Some(below) = self.clips.last() {
            for (m, b) in mask.iter_mut().zip(below) {
                *m *= b;
            }
        }
        self.clips.push(mask);
    }

    /// Coverage of a path given in font units, under the current transform.
    /// `None` when the path leaves the coordinate range (the glyph fails).
    fn rasterize(&mut self, draw: impl FnOnce(&mut Pen)) -> Option<Vec<f32>> {
        if !self.spend() {
            return None;
        }
        let mut pen = Pen {
            raster: Rasterizer::new(self.w, self.h),
            transform: self.current(),
            start: point(0.0, 0.0),
            at: point(0.0, 0.0),
            overflow: false,
        };
        draw(&mut pen);
        pen.close();
        if pen.overflow {
            self.failed = true;
            return None;
        }
        let mut mask = vec![0.0; self.w * self.h];
        pen.raster.for_each_pixel(|i, c| mask[i] = c.min(1.0));
        Some(mask)
    }
}

impl PaintSink for Painter<'_> {
    fn push_transform(&mut self, transform: Matrix<f32>) {
        if !self.skip(TRANSFORM, false) {
            self.transforms.push(self.current() * transform);
        }
    }

    fn pop_transform(&mut self) {
        if !self.unskip(TRANSFORM) && self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        if self.failed || self.skip(CLIP, false) {
            return;
        }
        let face = self.face;
        let mask = self.rasterize(|pen| {
            if let Some(outline) = face.outline_glyphs().get(glyph) {
                // A broken outline clips to what was drawn of it.
                let _ = outline.draw(&DrawOptions::new(), DrawMemory::Scratch, pen);
            }
        });
        if let Some(mask) = mask {
            self.push_mask(mask);
        }
    }

    fn push_clip_box(&mut self, b: BoundingBox<f32>) {
        if self.failed || self.skip(CLIP, false) {
            return;
        }
        let mask = self.rasterize(|pen| {
            pen.move_to(b.x_min, b.y_min);
            pen.line_to(b.x_max, b.y_min);
            pen.line_to(b.x_max, b.y_max);
            pen.line_to(b.x_min, b.y_max);
            pen.close();
        });
        if let Some(mask) = mask {
            self.push_mask(mask);
        }
    }

    fn pop_clip(&mut self) {
        if !self.unskip(CLIP) {
            self.clips.pop();
        }
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let Some(inverse) = invert(self.current()) else {
            return;
        };
        if !self.spend() {
            return;
        }
        let (w, palette) = (self.w, self.palette);
        let clip = self.clips.last();
        let (layer, _) = self
            .layers
            .last_mut()
            .expect("the base layer is never popped");
        for (i, dst) in layer.iter_mut().enumerate() {
            let cover = clip.map_or(1.0, |c| c[i]);
            if cover <= 0.0 {
                continue;
            }
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let p = inverse * Point::new(x, y);
            let src = color_at(&brush, palette, p).map(|c| c * cover);
            *dst = composite(src, *dst, CompositeMode::SrcOver);
        }
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        if self.failed {
            return;
        }
        let full = self.layers.len() >= MAX_LAYERS;
        if !self.skip(LAYER, full) {
            self.layers.push((vec![[0.0; 4]; self.w * self.h], mode));
        }
    }

    fn pop_layer(&mut self) {
        if self.unskip(LAYER) {
            return;
        }
        if self.layers.len() < 2 || !self.spend() {
            return;
        }
        let (top, mode) = self.layers.pop().expect("checked above");
        let (below, _) = self.layers.last_mut().expect("checked above");
        for (dst, src) in below.iter_mut().zip(top) {
            *dst = composite(src, *dst, mode);
        }
    }
}

fn invert(m: Matrix<f32>) -> Option<Matrix<f32>> {
    let det = m.xx * m.yy - m.xy * m.yx;
    if det.abs() < 1e-12 {
        return None;
    }
    let (xx, xy, yx, yy) = (m.yy / det, -m.xy / det, -m.yx / det, m.xx / det);
    Some(Matrix {
        xx,
        yx,
        xy,
        yy,
        dx: -(xx * m.dx + xy * m.dy),
        dy: -(yx * m.dx + yy * m.dy),
    })
}

/// Feeds a path in font units, transformed to pixels, to the rasterizer.
struct Pen {
    raster: Rasterizer,
    transform: Matrix<f32>,
    start: RPoint,
    at: RPoint,
    /// A point fell outside `MAX_COORD` (or was not a number).
    overflow: bool,
}

impl Pen {
    fn map(&mut self, x: f32, y: f32) -> RPoint {
        let p = self.transform * Point::new(x, y);
        // `!(a <= b)` is also true for NaN.
        if !(p.x.abs() <= MAX_COORD && p.y.abs() <= MAX_COORD) {
            self.overflow = true;
        }
        point(
            p.x.clamp(-MAX_COORD, MAX_COORD),
            p.y.clamp(-MAX_COORD, MAX_COORD),
        )
    }
}

impl PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = self.map(x, y);
        self.at = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.map(x, y);
        self.raster.draw_line(self.at, p);
        self.at = p;
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (c, p) = (self.map(cx, cy), self.map(x, y));
        self.raster.draw_quad(self.at, c, p);
        self.at = p;
    }

    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let (c0, c1, p) = (self.map(c0x, c0y), self.map(c1x, c1y), self.map(x, y));
        self.raster.draw_cubic(self.at, c0, c1, p);
        self.at = p;
    }

    fn close(&mut self) {
        if self.at != self.start {
            self.raster.draw_line(self.at, self.start);
            self.at = self.start;
        }
    }
}
