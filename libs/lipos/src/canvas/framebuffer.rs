// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`FramebufferCanvas`]: the CPU [`Canvas`] over a BGRA8888 buffer.
//!
//! Shapes land on whole pixels without anti-aliasing (glyphs keep coverage).
//! Opacity groups and rounded clips work by snapshot: the affected pixels are
//! copied when the group or clip is pushed and blended back (opacity) or
//! restored outside the rounded shape (clip) when it is popped. For src-over
//! painting this equals drawing into a separate layer, with memory bounded by
//! the clip region (opacity) or the corner boxes (rounded clip).

extern crate alloc;
use alloc::vec::Vec;

use super::layers::{Layer, Snapshot};
use super::{Bitmap, Canvas, Color, Paint, Radii};
use crate::layout::{Point, Rect};
use lipos_raster::{self as raster, RoundRect};
use lipos_text::fonts::Fonts;
use lipos_text::run::TextRun;

/// Pushes deeper than this are ignored (their pops too); drawing keeps the
/// clip in force at that depth.
const CLIP_STACK_DEPTH: usize = 32;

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
}

impl<'fb> FramebufferCanvas<'fb> {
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
        let (x0, y0) = (rect.x as i32, rect.y as i32);
        let (x1, y1) = ((rect.x + rect.w) as i32, (rect.y + rect.h) as i32);
        (x1 > x0 && y1 > y0)
            .then(|| RoundRect::new(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32, radii.pixels()))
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
            Paint::Solid(c) => self.raster().fill_round(&shape, c.as_bgra_bytes()),
            Paint::Linear(g) => {
                let shade = g.shader(rect);
                self.raster()
                    .fill_round_with(&shape, |x, y| shade(x, y).as_bgra_bytes());
            }
        }
    }

    fn stroke_round_rect(&mut self, rect: Rect, radii: Radii, width: f32, paint: &Paint) {
        let Some(shape) = Self::shape(rect, radii) else {
            return;
        };
        let width = if width.is_finite() && width > 1.0 {
            (width + 0.5) as u32
        } else {
            1
        };
        match paint {
            Paint::Solid(c) if width == 1 => {
                self.raster().stroke_round(&shape, c.as_bgra_bytes());
            }
            Paint::Solid(c) => {
                let c = c.as_bgra_bytes();
                self.raster().stroke_round_with(&shape, width, |_, _| c);
            }
            Paint::Linear(g) => {
                let shade = g.shader(rect);
                self.raster()
                    .stroke_round_with(&shape, width, |x, y| shade(x, y).as_bgra_bytes());
            }
        }
    }

    fn draw_line(&mut self, a: Point, b: Point, color: Color) {
        // `as` saturates far-off endpoints; the raster clips before walking.
        let (ax, ay) = (a.x as i32, a.y as i32);
        let (bx, by) = (b.x as i32, b.y as i32);
        self.raster().line(ax, ay, bx, by, color.as_bgra_bytes());
    }

    fn draw_text_run(&mut self, origin: Point, run: &TextRun, color: Color, fonts: &Fonts) {
        let clip = self.clip().ints;
        let size = (self.width, self.height, self.stride as usize);
        let color = color.as_bgra_bytes();
        fonts.draw_run(self.pixels, size, (origin.x, origin.y), run, color, clip);
    }

    fn draw_bitmap(&mut self, dest: Rect, bitmap: &Bitmap) {
        let (bw, bh) = (bitmap.width(), bitmap.height());
        let Some(shape) = Self::shape(dest, Radii::ZERO) else {
            return;
        };
        if bw == 0 || bh == 0 {
            return;
        }
        let src = bitmap.pixels();
        let (x0, y0, w, h) = (
            shape.x as i64,
            shape.y as i64,
            shape.w as i64,
            shape.h as i64,
        );
        // Nearest neighbour from the destination pixel's center.
        self.raster().fill_round_with(&shape, |x, y| {
            let sx = ((x - x0) * i64::from(bw) / w).clamp(0, i64::from(bw) - 1) as usize;
            let sy = ((y - y0) * i64::from(bh) / h).clamp(0, i64::from(bh) - 1) as usize;
            let at = (sy * bw as usize + sx) * 4;
            [src[at], src[at + 1], src[at + 2], src[at + 3]]
        });
    }

    fn push_clip(&mut self, rect: Rect, radii: Radii) {
        if self.clips.len() >= CLIP_STACK_DEPTH {
            self.clip_overflow += 1;
            return;
        }
        let current = self.clip();
        let r = current.rect.intersect(&rect).unwrap_or(Rect::ZERO);
        let ints = (
            r.x as i32,
            r.y as i32,
            (r.x + r.w) as i32,
            (r.y + r.h) as i32,
        );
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
}
