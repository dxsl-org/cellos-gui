// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`FramebufferCanvas`]: the CPU [`Canvas`] over a BGRA8888 buffer.
//!
//! Straight edges land on whole pixels; rounded corners, slanted lines and
//! glyphs are anti-aliased.
//! Opacity groups and rounded clips work by snapshot: the affected pixels are
//! copied when the group or clip is pushed and blended back (opacity) or
//! restored outside the rounded shape (clip) when it is popped. For src-over
//! painting this equals drawing into a separate layer, with memory bounded by
//! the clip region (opacity) or the corner boxes (rounded clip).

extern crate alloc;
use alloc::vec::Vec;

use super::geometry::{clip_ints, pixel_shape, shadow_params, stroke_px, CLIP_STACK_DEPTH};
use super::layer_buffer::{self, LayerPixels};
use super::layers::{Layer, Snapshot};
use super::mesh::{self, Sprite, Vertex2D};
use super::path::{FillRule, Path, StrokeStyle};
use super::path_raster;
use super::path_stroke::{contour_edges, expand_stroke, flatten_path};
use super::{Bitmap, BoxShadow, Canvas, Color, LayerStyle, Paint, Radii, ScaledCanvas};
use crate::layout::{Point, Rect};
use lipos_raster::{self as raster, RoundRect};
use lipos_text::fonts::Fonts;
use lipos_text::run::TextRun;

/// One pushed clip: its rectangle and, for rounded corners, what to restore.
struct Clip {
    rect: Rect,
    /// `(x0, y0, x1, y1)`, whole pixels inside the buffer.
    ints: (i32, i32, i32, i32),
    /// The rounded shape and the pixels of its corner boxes at push time.
    round: Option<(RoundRect, Vec<Snapshot>)>,
}

/// Software rasterizer that writes directly into a BGRA8888 framebuffer slice.
///
/// `'fb` ties the canvas to the caller's borrow of the target's pixel buffer.
/// `width`/`height` are clamped to what `pixels` and `stride` really hold, so a
/// short buffer or a too-small stride loses pixels instead of panicking.
pub struct FramebufferCanvas<'fb> {
    pixels: &'fb mut [u8],
    stride: u32,
    width: u32,
    height: u32,
    clips: Vec<Clip>,
    /// Pushes past `CLIP_STACK_DEPTH`; their pops are absorbed.
    clip_overflow: usize,
    layers: Vec<Layer>,
    /// Halvings for bitmaps drawn small, kept by the renderer across frames.
    mips: Option<&'fb mut super::MipCache>,
}

impl<'fb> FramebufferCanvas<'fb> {
    /// Draw bitmaps shrunk past half their size from `cache`'s halvings
    /// (without one, they are sampled directly and may shimmer).
    pub fn with_mips(mut self, cache: &'fb mut super::MipCache) -> Self {
        self.mips = Some(cache);
        self
    }

    /// Wrap a BGRA8888 buffer with `stride` bytes per row; `width` is clamped
    /// to `stride / 4` and `height` to the rows `pixels` fully holds.
    pub fn new(pixels: &'fb mut [u8], stride: u32, width: u32, height: u32) -> Self {
        let width = width.min(stride / 4);
        let row_bytes = width as usize * 4;
        let rows = if width == 0 || pixels.len() < row_bytes {
            0
        } else {
            (pixels.len() - row_bytes) / stride as usize + 1
        };
        let height = height.min(u32::try_from(rows).unwrap_or(u32::MAX));
        let full = Clip {
            rect: Rect::new(0.0, 0.0, width as f32, height as f32),
            ints: (0, 0, width as i32, height as i32),
            round: None,
        };
        Self {
            pixels,
            stride,
            width,
            height,
            clips: alloc::vec![full],
            clip_overflow: 0,
            layers: Vec::new(),
            mips: None,
        }
    }

    fn clip(&self) -> &Clip {
        self.clips
            .last()
            .expect("the full-surface clip is never popped")
    }

    /// The raster canvas over this buffer, limited to the active clip.
    fn raster(&mut self) -> raster::Canvas<'_> {
        let (x0, y0, x1, y1) = self.clip().ints;
        raster::Canvas::new(self.pixels, self.width, self.height, self.stride as usize).clip_to(
            x0,
            y0,
            (x1 - x0).max(0) as u32,
            (y1 - y0).max(0) as u32,
        )
    }

    /// `rect` snapped to whole pixels the way `fill_rect` does.
    fn shape(rect: Rect, radii: Radii) -> Option<RoundRect> {
        pixel_shape(rect, radii)
    }

    /// A rotated or skewed layer: drawn into a buffer of its own (twice, see
    /// `layer_buffer`), then mapped onto the clip's pixels it covers.
    fn paint_offscreen(
        &mut self,
        bounds: Rect,
        t: crate::math::Affine,
        opacity: f32,
        paint: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        let clip = self.clip();
        let Some(plan) = layer_buffer::plan_offscreen_layer(bounds, t, clip.rect, clip.ints) else {
            return;
        };
        let (width, height, scale) = (plan.width, plan.height, plan.scale);
        let n = width as usize * height as usize;
        let origin = Point::new(-plan.bounds.x * scale, -plan.bounds.y * scale);
        let mut draw = |white: bool| {
            let mut px = layer_buffer::backdrop(n, white);
            let mut fb = FramebufferCanvas::new(&mut px, width * 4, width, height);
            paint(&mut ScaledCanvas::with_offset(&mut fb, scale, origin));
            px
        };
        let (mut black, white) = (draw(false), draw(true));
        layer_buffer::coverage(&mut black, &white);
        let layer = LayerPixels {
            pixels: black,
            width,
            height,
            scale,
            bounds: plan.bounds,
        };
        layer_buffer::composite(
            self.pixels,
            self.stride as usize,
            plan.clip_ints,
            &layer,
            plan.to_layer,
            opacity,
        );
    }

    fn snapshot(&self, (x0, y0, x1, y1): (i32, i32, i32, i32)) -> Snapshot {
        Snapshot::take(self.pixels, self.stride as usize, x0, y0, x1, y1)
    }
}

impl Canvas for FramebufferCanvas<'_> {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if let Some(shape) = Self::shape(rect, Radii::ZERO) {
            self.raster().fill_round(&shape, color.as_bgra_bytes());
        }
    }

    fn fill_round_rect(&mut self, rect: Rect, radii: Radii, paint: &Paint) {
        let Some(shape) = Self::shape(rect, radii) else {
            return;
        };
        match paint {
            Paint::Solid(c) => {
                let c = c.as_bgra_bytes();
                self.raster().fill_round_smooth(&shape, Some(c), |_, _| c);
            }
            Paint::Linear(g) => {
                let shade = g.shader(rect);
                self.raster()
                    .fill_round_smooth(&shape, None, |x, y| shade(x, y).as_bgra_bytes());
            }
            Paint::Radial(g) => {
                let shade = g.shader(rect);
                self.raster()
                    .fill_round_smooth(&shape, None, |x, y| shade(x, y).as_bgra_bytes());
            }
        }
    }

    fn stroke_round_rect(&mut self, rect: Rect, radii: Radii, width: f32, paint: &Paint) {
        let Some(shape) = Self::shape(rect, radii) else {
            return;
        };
        let width = stroke_px(width);
        match paint {
            Paint::Solid(c) => {
                let c = c.as_bgra_bytes();
                self.raster()
                    .stroke_round_smooth(&shape, width, Some(c), |_, _| c);
            }
            Paint::Linear(g) => {
                let shade = g.shader(rect);
                self.raster()
                    .stroke_round_smooth(&shape, width, None, |x, y| shade(x, y).as_bgra_bytes());
            }
            Paint::Radial(g) => {
                let shade = g.shader(rect);
                self.raster()
                    .stroke_round_smooth(&shape, width, None, |x, y| shade(x, y).as_bgra_bytes());
            }
        }
    }

    fn draw_line(&mut self, a: Point, b: Point, color: Color) {
        // The raster limits the walk to the clip, so far-off endpoints are cheap.
        self.raster()
            .line_smooth(a.x, a.y, b.x, b.y, color.as_bgra_bytes());
    }

    fn stroke_line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        self.raster()
            .line_wide(a.x, a.y, b.x, b.y, width, color.as_bgra_bytes());
    }

    fn draw_text_run(&mut self, origin: Point, run: &TextRun, color: Color, fonts: &Fonts) {
        let clip = self.clip().ints;
        let size = (self.width, self.height, self.stride as usize);
        let color = color.as_bgra_bytes();
        fonts.draw_run(self.pixels, size, (origin.x, origin.y), run, color, clip);
    }

    fn draw_bitmap(&mut self, dest: Rect, bitmap: &Bitmap) {
        let Some(shape) = Self::shape(dest, Radii::ZERO) else {
            return;
        };
        if bitmap.width() == 0 || bitmap.height() == 0 {
            return;
        }
        let (x0, y0) = (i64::from(shape.x), i64::from(shape.y));
        let (w, h) = (u64::from(shape.w), u64::from(shape.h));
        let level = self.mips.as_deref_mut().and_then(|m| m.level(bitmap, w, h));
        let source = level.as_ref().unwrap_or(bitmap);
        self.raster().fill_round_with(&shape, |x, y| {
            super::resample::sample(source, w, h, (x - x0) as u64, (y - y0) as u64)
        });
    }

    fn draw_shadow(&mut self, rect: Rect, radii: Radii, shadow: &BoxShadow) {
        let Some(shape) = Self::shape(rect, radii) else {
            return;
        };
        let Some((offset_x, offset_y, spread)) = shadow_params(shadow) else {
            return;
        };
        let color = shadow.color.as_bgra_bytes();
        if spread == 0 {
            let moved = RoundRect::new(
                shape.x.saturating_add(offset_x),
                shape.y.saturating_add(offset_y),
                shape.w,
                shape.h,
                shape.radii,
            );
            self.raster()
                .fill_round_smooth(&moved, Some(color), |_, _| color);
            return;
        }
        let cast = raster::Shadow {
            color,
            opacity: color[3],
            spread,
            offset_x,
            offset_y,
        };
        self.raster().drop_shadow(&[shape], &cast);
    }

    fn push_clip(&mut self, rect: Rect, radii: Radii) {
        if self.clips.len() >= CLIP_STACK_DEPTH {
            self.clip_overflow += 1;
            return;
        }
        let current = self.clip();
        let r = current.rect.intersect(&rect).unwrap_or(Rect::ZERO);
        let ints = clip_ints(r);
        let round = Self::shape(rect, radii)
            .filter(|_| !radii.is_zero())
            .map(|shape| {
                let boxes = super::layers::corner_boxes(&shape, ints);
                let saved = boxes.into_iter().map(|b| self.snapshot(b)).collect();
                (shape, saved)
            });
        self.clips.push(Clip {
            rect: r,
            ints,
            round,
        });
    }

    fn pop_clip(&mut self) {
        if self.clip_overflow > 0 {
            self.clip_overflow -= 1;
            return;
        }
        if self.clips.len() <= 1 {
            return;
        }
        if let Some(Clip {
            round: Some((shape, saved)),
            ..
        }) = self.clips.pop()
        {
            for snap in &saved {
                snap.restore_outside(self.pixels, self.stride as usize, &shape);
            }
        }
    }

    fn clip_rect(&self) -> Option<Rect> {
        Some(self.clip().rect)
    }

    fn push_opacity(&mut self, alpha: f32) {
        let alpha = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let snapshot = (alpha < 1.0).then(|| self.snapshot(self.clip().ints));
        self.layers.push(Layer { alpha, snapshot });
    }

    fn pop_opacity(&mut self) {
        if let Some(Layer {
            alpha,
            snapshot: Some(before),
        }) = self.layers.pop()
        {
            before.blend_back(self.pixels, self.stride as usize, alpha);
        }
    }

    fn paint_layer(
        &mut self,
        bounds: Rect,
        style: &LayerStyle,
        paint: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        let opacity = if style.opacity.is_finite() {
            style.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let t = style.transform;
        if opacity == 0.0 {
            return;
        }
        // A move or an even scale: drawn straight through, no buffer.
        if let Some(scale) = t.uniform_scale() {
            if opacity < 1.0 {
                self.push_opacity(opacity);
            }
            if t.is_identity() {
                paint(self);
            } else {
                paint(&mut ScaledCanvas::with_offset(
                    self,
                    scale,
                    Point::new(t.0[4], t.0[5]),
                ));
            }
            if opacity < 1.0 {
                self.pop_opacity();
            }
            return;
        }
        self.paint_offscreen(bounds, t, opacity, paint);
    }

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint) {
        if path.is_empty() || paint.is_transparent() {
            return;
        }
        let contours = flatten_path(path.cmds(), 0.25);
        let edges = contour_edges(&contours);
        let clip = self.clip().ints;
        path_raster::rasterize_edges(
            self.pixels,
            self.stride as usize,
            clip,
            &edges,
            path.bounds(),
            rule,
            paint,
        );
    }

    fn stroke_path(&mut self, path: &Path, stroke: &StrokeStyle, paint: &Paint) {
        if path.is_empty()
            || paint.is_transparent()
            || !stroke.width.is_finite()
            || stroke.width <= 0.0
        {
            return;
        }
        let contours = flatten_path(path.cmds(), 0.25);
        let expanded = expand_stroke(&contours, stroke);
        let edges = contour_edges(&expanded);
        let clip = self.clip().ints;
        let pad = stroke.width * 0.5;
        let b = path.bounds();
        let bounds = Rect::new(b.x - pad, b.y - pad, b.w + stroke.width, b.h + stroke.width);
        path_raster::rasterize_edges(
            self.pixels,
            self.stride as usize,
            clip,
            &edges,
            bounds,
            FillRule::NonZero,
            paint,
        );
    }

    fn draw_sprites(&mut self, bitmap: &Bitmap, sprites: &[Sprite]) {
        if sprites.is_empty() {
            return;
        }
        let clip = self.clip().ints;
        mesh::rasterize_sprites(self.pixels, self.stride as usize, clip, bitmap, sprites);
    }

    fn draw_mesh(&mut self, vertices: &[Vertex2D], indices: &[u32], texture: Option<&Bitmap>) {
        if vertices.is_empty() || indices.len() < 3 {
            return;
        }
        let clip = self.clip().ints;
        mesh::rasterize_mesh(
            self.pixels,
            self.stride as usize,
            clip,
            vertices,
            indices,
            texture,
        );
    }

    fn scroll_rect(&mut self, rect: Rect, dy: f32) -> bool {
        let whole = |v: f32| v.is_finite() && v == libm::roundf(v);
        if ![rect.x, rect.y, rect.w, rect.h, dy].into_iter().all(whole)
            || rect.x < 0.0
            || rect.y < 0.0
        {
            return false;
        }
        let (x, y) = (rect.x as usize, rect.y as usize);
        let w = (rect.w as usize).min((self.width as usize).saturating_sub(x));
        let h = (rect.h as usize).min((self.height as usize).saturating_sub(y));
        let shift = dy.abs() as usize;
        // Clamped by the surface: the caller's strip would be wrong.
        if w != rect.w as usize || h != rect.h as usize || shift >= h {
            return false;
        }
        let (stride, bytes) = (self.stride as usize, w * 4);
        let row = |r: usize| (y + r) * stride + x * 4;
        // Copy in the direction that never reads a row already overwritten.
        if dy > 0.0 {
            for r in (0..h - shift).rev() {
                self.pixels
                    .copy_within(row(r)..row(r) + bytes, row(r + shift));
            }
        } else {
            for r in shift..h {
                self.pixels
                    .copy_within(row(r)..row(r) + bytes, row(r - shift));
            }
        }
        true
    }
}
