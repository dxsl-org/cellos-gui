// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`ScaledCanvas`]: logical-pixel drawing on a surface with more (or fewer)
//! physical pixels per logical pixel (a HiDPI display).

extern crate alloc;
use alloc::vec::Vec;

use super::{
    Bitmap, BoxShadow, Canvas, Color, FillRule, LayerStyle, Paint, Path, Radii, Sprite,
    StrokeStyle, Vertex2D,
};
use crate::layout::{Point, Rect};
use crate::math::Affine;
use crate::text::{Fonts, TextRun};

/// Takes logical coordinates and draws them `scale` times larger on the
/// canvas it wraps. Rect edges land on whole physical pixels, so a 1 px
/// border stays sharp at 125 % or 150 %; text is rasterised at its scaled
/// size, not enlarged.
pub struct ScaledCanvas<'a> {
    inner: &'a mut dyn Canvas,
    scale: f32,
    /// Added after scaling, in the inner canvas's pixels.
    offset: Point,
}

impl<'a> ScaledCanvas<'a> {
    /// Draw on `inner` with `scale` physical pixels per logical pixel.
    pub fn new(inner: &'a mut dyn Canvas, scale: f32) -> Self {
        Self::with_offset(inner, scale, Point::new(0.0, 0.0))
    }

    /// Draw on `inner` with `scale` pixels per unit, then moved by `offset`
    /// (inner pixels): `(x, y)` lands at `(x × scale + offset.x, …)`.
    pub fn with_offset(inner: &'a mut dyn Canvas, scale: f32, offset: Point) -> Self {
        Self {
            inner,
            scale,
            offset,
        }
    }

    fn len(&self, v: f32) -> f32 {
        v * self.scale
    }

    fn point(&self, p: Point) -> Point {
        Point::new(
            p.x * self.scale + self.offset.x,
            p.y * self.scale + self.offset.y,
        )
    }

    /// `r` in physical pixels, each edge on a whole pixel.
    fn rect(&self, r: Rect) -> Rect {
        let (s, o) = (self.scale, self.offset);
        // A plain move keeps the inner canvas's own pixel snapping, so a
        // moved subtree draws exactly as it would in place.
        if s == 1.0 {
            return r.offset(o.x, o.y);
        }
        let (x0, y0) = (libm::roundf(r.x * s + o.x), libm::roundf(r.y * s + o.y));
        let (x1, y1) = (
            libm::roundf((r.x + r.w) * s + o.x),
            libm::roundf((r.y + r.h) * s + o.y),
        );
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    /// This canvas's mapping onto the inner one.
    fn to_inner(&self) -> Affine {
        Affine([
            self.scale,
            0.0,
            0.0,
            self.scale,
            self.offset.x,
            self.offset.y,
        ])
    }

    fn radii(&self, r: Radii) -> Radii {
        Radii {
            top_left: self.len(r.top_left),
            top_right: self.len(r.top_right),
            bottom_right: self.len(r.bottom_right),
            bottom_left: self.len(r.bottom_left),
        }
    }
}

/// `run` as if shaped at `scale` times its size: positions scale with it
/// (advances are linear, no hinting).
pub(crate) fn scaled_run(run: &TextRun, scale: f32) -> TextRun {
    let mut out = run.clone();
    out.px *= scale;
    out.width *= scale;
    out.ascent *= scale;
    out.line_height *= scale;
    for g in &mut out.glyphs {
        g.x *= scale;
        g.y *= scale;
    }
    for r in &mut out.bidi_runs {
        r.x *= scale;
        r.width *= scale;
    }
    out
}

impl Canvas for ScaledCanvas<'_> {
    /// Width in logical pixels.
    fn width(&self) -> u32 {
        (self.inner.width() as f32 / self.scale) as u32
    }

    /// Height in logical pixels.
    fn height(&self) -> u32 {
        (self.inner.height() as f32 / self.scale) as u32
    }

    fn scale(&self) -> f32 {
        self.scale * self.inner.scale()
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        let r = self.rect(rect);
        self.inner.fill_rect(r, color);
    }

    fn fill_round_rect(&mut self, rect: Rect, radii: Radii, paint: &Paint) {
        let (r, radii) = (self.rect(rect), self.radii(radii));
        self.inner.fill_round_rect(r, radii, paint);
    }

    fn stroke_round_rect(&mut self, rect: Rect, radii: Radii, width: f32, paint: &Paint) {
        let (r, radii) = (self.rect(rect), self.radii(radii));
        let w = libm::roundf(width * self.scale).max(1.0);
        self.inner.stroke_round_rect(r, radii, w, paint);
    }

    /// As many 1 px lines side by side as the scale rounds to, so a line keeps
    /// its logical weight.
    fn draw_line(&mut self, a: Point, b: Point, color: Color) {
        let (a, b) = (self.point(a), self.point(b));
        let n = (libm::roundf(self.scale) as i32).max(1);
        let steep = (b.y - a.y).abs() > (b.x - a.x).abs();
        for k in 0..n {
            let d = k as f32;
            let (oa, ob) = if steep {
                (Point::new(a.x + d, a.y), Point::new(b.x + d, b.y))
            } else {
                (Point::new(a.x, a.y + d), Point::new(b.x, b.y + d))
            };
            self.inner.draw_line(oa, ob, color);
        }
    }

    fn stroke_line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        let (a, b) = (self.point(a), self.point(b));
        self.inner.stroke_line(a, b, self.len(width), color);
    }

    fn draw_text_run(&mut self, origin: Point, run: &TextRun, color: Color, fonts: &Fonts) {
        let run = scaled_run(run, self.scale);
        let origin = self.point(origin);
        self.inner.draw_text_run(origin, &run, color, fonts);
    }

    fn draw_bitmap(&mut self, dest: Rect, bitmap: &Bitmap) {
        let r = self.rect(dest);
        self.inner.draw_bitmap(r, bitmap);
    }

    fn draw_shadow(&mut self, rect: Rect, radii: Radii, shadow: &BoxShadow) {
        let s = shadow.clamped();
        let scaled = BoxShadow {
            color: s.color,
            blur: self.len(s.blur),
            offset_x: self.len(s.offset_x),
            offset_y: self.len(s.offset_y),
        };
        let (r, radii) = (self.rect(rect), self.radii(radii));
        self.inner.draw_shadow(r, radii, &scaled);
    }

    fn push_clip(&mut self, rect: Rect, radii: Radii) {
        let (r, radii) = (self.rect(rect), self.radii(radii));
        self.inner.push_clip(r, radii);
    }

    fn pop_clip(&mut self) {
        self.inner.pop_clip();
    }

    /// The active clip in logical pixels.
    fn clip_rect(&self) -> Option<Rect> {
        let (s, o) = (self.scale, self.offset);
        self.inner
            .clip_rect()
            .map(|r| Rect::new((r.x - o.x) / s, (r.y - o.y) / s, r.w / s, r.h / s))
    }

    fn push_opacity(&mut self, alpha: f32) {
        self.inner.push_opacity(alpha);
    }

    fn pop_opacity(&mut self) {
        self.inner.pop_opacity();
    }

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint) {
        let transformed = path.transformed(self.to_inner());
        self.inner.fill_path(&transformed, rule, paint);
    }

    fn stroke_path(&mut self, path: &Path, stroke: &StrokeStyle, paint: &Paint) {
        let transformed = path.transformed(self.to_inner());
        let scaled = StrokeStyle {
            width: self.len(stroke.width),
            cap: stroke.cap,
            join: stroke.join,
        };
        self.inner.stroke_path(&transformed, &scaled, paint);
    }

    fn draw_sprites(&mut self, bitmap: &Bitmap, sprites: &[Sprite]) {
        let to_inner = self.to_inner();
        let scaled: Vec<Sprite> = sprites
            .iter()
            .map(|sp| Sprite {
                src: sp.src,
                dst: sp.dst,
                transform: to_inner.then(sp.transform),
                tint: sp.tint,
            })
            .collect();
        self.inner.draw_sprites(bitmap, &scaled);
    }

    fn draw_mesh(&mut self, vertices: &[Vertex2D], indices: &[u32], texture: Option<&Bitmap>) {
        let scaled: Vec<Vertex2D> = vertices
            .iter()
            .map(|v| Vertex2D {
                pos: self.point(v.pos),
                uv: v.uv,
                color: v.color,
            })
            .collect();
        self.inner.draw_mesh(&scaled, indices, texture);
    }

    /// The layer's transform conjugated into the inner canvas's pixels; its
    /// drawing is scaled the same way inside.
    fn paint_layer(
        &mut self,
        bounds: Rect,
        style: &LayerStyle,
        paint: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        let to_inner = self.to_inner();
        let Some(from_inner) = to_inner.invert() else {
            return;
        };
        let inner_style = LayerStyle {
            opacity: style.opacity,
            transform: to_inner.then(style.transform).then(from_inner),
        };
        let (scale, offset) = (self.scale, self.offset);
        self.inner
            .paint_layer(to_inner.map_rect(bounds), &inner_style, &mut |c| {
                paint(&mut ScaledCanvas::with_offset(c, scale, offset));
            });
    }
}

#[cfg(test)]
#[path = "scaled_tests.rs"]
mod tests;
