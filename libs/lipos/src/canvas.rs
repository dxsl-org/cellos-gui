// SPDX-License-Identifier: MIT OR Apache-2.0
//! What widgets draw on: the [`Canvas`] trait, its CPU implementation
//! [`FramebufferCanvas`], and what it draws with ([`Color`], [`Paint`],
//! [`Radii`], [`Bitmap`], [`BoxShadow`], shaped text from [`crate::text`]).
//!
//! The trait is the contract a backend implements; each call maps to GPU
//! primitives as well as to the CPU raster (see `docs/canvas-gpu-mapping.md`).
//!
//! Color layout: `Color(u32)` = BGRA packed LE: bits 0–7 = B, 8–15 = G, 16–23 = R, 24–31 = A.
//! This matches BGRA8888 little-endian framebuffer byte order (B at lowest address).

mod bitmap;
mod framebuffer;
mod geometry;
mod layer_buffer;
mod layers;
mod mesh;
mod mip;
mod paint;
mod path;
mod path_raster;
mod path_stroke;
#[cfg(test)]
mod radial_tests;
mod resample;
#[cfg(test)]
mod resample_tests;
mod scaled;
mod shadow;
#[cfg(test)]
mod tests;
mod texture;
#[cfg(test)]
mod texture_tests;

pub use bitmap::Bitmap;
pub use framebuffer::FramebufferCanvas;
pub use geometry::{clip_ints, pixel_shape, shadow_params, stroke_px, CLIP_STACK_DEPTH};
pub use layer_buffer::{plan_offscreen_layer, OffscreenPlan};
pub use layers::corner_boxes;
pub use mesh::{sprite_src_rect, Sprite, Vertex2D};
pub use mip::{halve, MipCache};
pub use paint::{GradientStop, LinearGradient, Paint, RadialGradient, Radii};
pub use path::{FillRule, LineCap, LineJoin, Path, PathBuilder, PathCmd, StrokeStyle};
pub use path_stroke::{contour_edges, expand_stroke, flatten_path, PathContour};
pub use scaled::ScaledCanvas;
pub use shadow::BoxShadow;
pub use texture::Texture;

use crate::layout::{Point, Rect};
use crate::text::{Fonts, TextRun};

// ─── Color ───────────────────────────────────────────────────────────────────

/// Packed BGRA colour, the byte order of `PixelFormat::Bgra8888`.
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct Color(pub(crate) u32);

impl Color {
    /// Fully transparent black (all channels 0).
    pub const TRANSPARENT: Self = Self(0x0000_0000);
    /// Opaque black.
    pub const BLACK: Self = Self(0xFF00_0000);
    /// Opaque white.
    pub const WHITE: Self = Self(0xFFFF_FFFF);
    /// Opaque pure red.
    pub const RED: Self = Self(0xFF00_00FF);
    /// Opaque pure green.
    pub const GREEN: Self = Self(0xFF00_FF00);
    /// Opaque pure blue.
    pub const BLUE: Self = Self(0xFFFF_0000);
    /// Opaque mid gray (128, 128, 128).
    pub const GRAY: Self = Self(0xFF80_8080);
    /// Opaque dark gray (64, 64, 64).
    pub const DARK_GRAY: Self = Self(0xFF40_4040);
    /// Opaque yellow (red + green).
    pub const YELLOW: Self = Self(0xFF00_FFFF); // BGRA: B=0 G=FF R=FF A=FF
    /// Opaque cyan (green + blue).
    pub const CYAN: Self = Self(0xFFFF_FF00); // BGRA: B=FF G=FF R=0 A=FF
    /// Opaque magenta (red + blue).
    pub const MAGENTA: Self = Self(0xFFFF_00FF); // BGRA: B=FF G=0 R=FF A=FF

    /// Construct from BGRA channels.
    pub const fn bgra(b: u8, g: u8, r: u8, a: u8) -> Self {
        Self((b as u32) | ((g as u32) << 8) | ((r as u32) << 16) | ((a as u32) << 24))
    }

    /// Construct from RGB channels (fully opaque).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::bgra(b, g, r, 0xFF)
    }
    /// Construct from RGBA channels.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::bgra(b, g, r, a)
    }

    /// Return packed BGRA bytes in little-endian order.
    pub const fn as_bgra_bytes(self) -> [u8; 4] {
        [
            (self.0 & 0xFF) as u8,
            ((self.0 >> 8) & 0xFF) as u8,
            ((self.0 >> 16) & 0xFF) as u8,
            ((self.0 >> 24) & 0xFF) as u8,
        ]
    }

    #[inline]
    /// Blue channel.
    pub fn b(self) -> u8 {
        (self.0 & 0xFF) as u8
    }
    #[inline]
    /// Green channel.
    pub fn g(self) -> u8 {
        (self.0 >> 8 & 0xFF) as u8
    }
    #[inline]
    /// Red channel.
    pub fn r(self) -> u8 {
        (self.0 >> 16 & 0xFF) as u8
    }
    #[inline]
    /// Alpha channel; 255 is opaque.
    pub fn a(self) -> u8 {
        (self.0 >> 24 & 0xFF) as u8
    }

    /// Same colour with alpha replaced by `a`.
    pub fn with_alpha(self, a: u8) -> Self {
        Self((self.0 & 0x00FF_FFFF) | ((a as u32) << 24))
    }

    /// Alpha-blend `src` over `dst` (both BGRA). Uses `src.a` as blend factor.
    #[inline]
    pub fn blend_over(src: Color, dst: Color) -> Color {
        let sa = src.a() as u32;
        if sa == 0 {
            return dst;
        }
        if sa == 255 {
            return src;
        }
        let inv = 255 - sa;
        Color::bgra(
            ((src.b() as u32 * sa + dst.b() as u32 * inv) / 255) as u8,
            ((src.g() as u32 * sa + dst.g() as u32 * inv) / 255) as u8,
            ((src.r() as u32 * sa + dst.r() as u32 * inv) / 255) as u8,
            255,
        )
    }
}

/// How [`Canvas::paint_layer`] places and fades a layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerStyle {
    /// 0 transparent to 1 opaque, applied to the layer as a whole.
    pub opacity: f32,
    /// From the layer's coordinates to the canvas's.
    pub transform: crate::math::Affine,
}

impl Default for LayerStyle {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            transform: crate::math::Affine::IDENTITY,
        }
    }
}

// ─── Canvas ────────────────────────────────────────────────────────────────

/// A drawing surface: what a renderer gives widgets for one frame.
///
/// Coordinates are surface pixels. Drawing outside the active clip is
/// discarded. Pushes (`push_clip`, `push_opacity`) are balanced by pops in
/// reverse order within one frame.
pub trait Canvas {
    /// Surface width in pixels.
    fn width(&self) -> u32;

    /// Surface height in pixels.
    fn height(&self) -> u32;

    /// Device pixels per surface pixel: 1 unless the canvas scales what it
    /// draws. A shape `n / scale` wide lands on `n` whole device pixels.
    fn scale(&self) -> f32 {
        1.0
    }

    /// Fill `rect` with `color`.
    fn fill_rect(&mut self, rect: Rect, color: Color);

    /// Fill `rect` with rounded corners.
    fn fill_round_rect(&mut self, rect: Rect, radii: Radii, paint: &Paint);

    /// Outline `rect` with rounded corners: a band `width` pixels wide along
    /// the inside of the shape [`fill_round_rect`](Self::fill_round_rect)
    /// fills.
    fn stroke_round_rect(&mut self, rect: Rect, radii: Radii, width: f32, paint: &Paint);

    /// A 1 px line from `a` to `b`, both ends included.
    fn draw_line(&mut self, a: Point, b: Point, color: Color);

    /// A line `width` pixels wide from `a` to `b` with round ends, for short
    /// strokes such as check marks.
    fn stroke_line(&mut self, a: Point, b: Point, width: f32, color: Color);

    /// Draw `run` (from [`Fonts::shape`]) with its line's top-left at
    /// `origin`. `fonts` holds the font data its glyph ids refer to.
    fn draw_text_run(&mut self, origin: Point, run: &TextRun, color: Color, fonts: &Fonts);

    /// Draw `bitmap` scaled to `dest`, filtered (interpolated when enlarged,
    /// averaged when shrunk); at its own size it is copied pixel for pixel.
    fn draw_bitmap(&mut self, dest: Rect, bitmap: &Bitmap);

    /// Draw `shadow` cast by the box `rect` with `radii`, before the box
    /// itself. It may reach [`BoxShadow::REACH`] past `rect`.
    fn draw_shadow(&mut self, rect: Rect, radii: Radii, shadow: &BoxShadow);

    /// Clip further drawing to `rect` with rounded corners (intersected with
    /// the active clip) until the matching [`pop_clip`](Self::pop_clip).
    fn push_clip(&mut self, rect: Rect, radii: Radii);

    /// End the most recent [`push_clip`](Self::push_clip).
    fn pop_clip(&mut self);

    /// The active clip's bounding rectangle.
    fn clip_rect(&self) -> Option<Rect>;

    /// Draw what follows, until the matching
    /// [`pop_opacity`](Self::pop_opacity), as one group with `alpha`
    /// (0 transparent to 1 opaque) applied to the whole group.
    fn push_opacity(&mut self, alpha: f32);

    /// End the most recent [`push_opacity`](Self::push_opacity).
    fn pop_opacity(&mut self);

    /// Draw what `paint` draws, in the layer's own coordinates (where
    /// `bounds`, what it covers, is), as one layer moved into place by
    /// `style.transform` and faded by `style.opacity`. A move or an even
    /// scale draws straight through; a rotation or skew needs an offscreen
    /// layer, which a canvas without one may draw untransformed.
    fn paint_layer(
        &mut self,
        bounds: Rect,
        style: &LayerStyle,
        paint: &mut dyn FnMut(&mut dyn Canvas),
    );

    /// Fill an arbitrary 2D vector `path` using `rule` and `paint`.
    fn fill_path(&mut self, _path: &Path, _rule: FillRule, _paint: &Paint) {}

    /// Stroke an arbitrary 2D vector `path` using `stroke` and `paint`.
    fn stroke_path(&mut self, _path: &Path, _stroke: &StrokeStyle, _paint: &Paint) {}

    /// Draw a batch of affine-transformed, tinted sprites from `bitmap` in one
    /// pass (ideal for 2D games, particles and tilemaps).
    fn draw_sprites(&mut self, _bitmap: &Bitmap, _sprites: &[Sprite]) {}

    /// Draw an indexed 2D triangle mesh (`indices.len() / 3` triangles),
    /// Gouraud-shaded by vertex colors and optionally textured by `texture`.
    fn draw_mesh(&mut self, _vertices: &[Vertex2D], _indices: &[u32], _texture: Option<&Bitmap>) {}

    /// Move the pixels of `rect` down by `dy` pixels (up when negative),
    /// inside `rect`: what scrolls out is lost, the strip it uncovers keeps
    /// its old pixels for the caller to repaint. `false` (the default) when
    /// the canvas cannot (no pixels of its own, or `rect`/`dy` not on whole
    /// pixels): the caller repaints all of `rect`.
    fn scroll_rect(&mut self, _rect: Rect, _dy: f32) -> bool {
        false
    }
}
