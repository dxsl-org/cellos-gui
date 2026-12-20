// SPDX-License-Identifier: MIT OR Apache-2.0
//! 2D triangle meshes ([`Vertex2D`]) and batched affine-transformed sprites
//! ([`Sprite`]) with CPU software rasterizers (`no_std`).

use super::{Bitmap, Color};
use crate::layout::{Point, Rect};
use crate::math::Affine;

/// One vertex of a 2D triangle mesh passed to [`Canvas::draw_mesh`](super::Canvas::draw_mesh).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex2D {
    /// Position in canvas coordinates.
    pub pos: Point,
    /// Normalized texture coordinates in `[0.0, 1.0]` when a texture is bound.
    pub uv: Point,
    /// Straight-alpha vertex color (multiplied with the sampled texel when textured).
    pub color: Color,
}

impl Vertex2D {
    /// Create a textured & tinted vertex.
    pub const fn new(pos: Point, uv: Point, color: Color) -> Self {
        Self { pos, uv, color }
    }

    /// Create an untextured colored vertex (`uv = (0, 0)`).
    pub const fn colored(pos: Point, color: Color) -> Self {
        Self {
            pos,
            uv: Point::new(0.0, 0.0),
            color,
        }
    }
}

/// One sprite instance in a batch passed to [`Canvas::draw_sprites`](super::Canvas::draw_sprites).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// Optional source sub-rectangle in bitmap pixels (`None` = full bitmap).
    pub src: Option<Rect>,
    /// Destination rectangle before `transform` is applied.
    pub dst: Rect,
    /// 2D affine transform applied to `dst` (rotation, scale, shear, translation).
    pub transform: Affine,
    /// Straight-alpha tint multiplying the sampled bitmap channels.
    pub tint: Color,
}

impl Sprite {
    /// Full-bitmap untinted sprite drawn into `dst` with identity transform.
    pub const fn new(dst: Rect) -> Self {
        Self {
            src: None,
            dst,
            transform: Affine::IDENTITY,
            tint: Color::WHITE,
        }
    }

    /// Select a source sub-rectangle (e.g. a tile or sprite-sheet frame).
    pub const fn src(mut self, src: Rect) -> Self {
        self.src = Some(src);
        self
    }

    /// Apply a 2D affine transform (rotation, scale, translation) to `dst`.
    pub const fn transform(mut self, transform: Affine) -> Self {
        self.transform = transform;
        self
    }

    /// Multiply sampled texel channels by `tint`.
    pub const fn tint(mut self, tint: Color) -> Self {
        self.tint = tint;
        self
    }
}

/// Resolved integer-clamped source sub-rect `(x, y, w, h)` for `sprite` inside
/// a `bw × bh` bitmap.
pub fn sprite_src_rect(sprite: &Sprite, bw: u32, bh: u32) -> Option<(f32, f32, f32, f32)> {
    if bw == 0 || bh == 0 {
        return None;
    }
    let (sx, sy, sw, sh) = match sprite.src {
        Some(r) if r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite() => {
            let x0 = r.x.clamp(0.0, bw as f32);
            let y0 = r.y.clamp(0.0, bh as f32);
            let x1 = (r.x + r.w).clamp(x0, bw as f32);
            let y1 = (r.y + r.h).clamp(y0, bh as f32);
            (x0, y0, x1 - x0, y1 - y0)
        }
        Some(_) => return None,
        None => (0.0, 0.0, bw as f32, bh as f32),
    };
    (sw > 0.0 && sh > 0.0).then_some((sx, sy, sw, sh))
}

/// Bilinearly sample `bitmap` at pixel-space coordinates `(u, v)` clamped to
/// `[min_x, max_x] × [min_y, max_y]`, returning straight BGRA `[b, g, r, a]`.
fn sample_bilinear_clamped(
    bitmap: &Bitmap,
    u: f32,
    v: f32,
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
) -> [u8; 4] {
    let bw = bitmap.width() as usize;
    let src = bitmap.pixels();
    let u = if u.is_finite() {
        u.clamp(min_x as f32 - 1.0, max_x as f32 + 1.0)
    } else {
        min_x as f32
    };
    let v = if v.is_finite() {
        v.clamp(min_y as f32 - 1.0, max_y as f32 + 1.0)
    } else {
        min_y as f32
    };
    let x0 = libm::floorf(u) as i32;
    let y0 = libm::floorf(v) as i32;
    let fx = ((u - x0 as f32).clamp(0.0, 1.0) * 256.0 + 0.5) as u32;
    let fy = ((v - y0 as f32).clamp(0.0, 1.0) * 256.0 + 0.5) as u32;
    let ix0 = x0.clamp(min_x, max_x) as usize;
    let ix1 = x0.saturating_add(1).clamp(min_x, max_x) as usize;
    let iy0 = y0.clamp(min_y, max_y) as usize;
    let iy1 = y0.saturating_add(1).clamp(min_y, max_y) as usize;

    let read = |x: usize, y: usize| -> [u32; 4] {
        let i = (y * bw + x) * 4;
        [
            u32::from(src[i]),
            u32::from(src[i + 1]),
            u32::from(src[i + 2]),
            u32::from(src[i + 3]),
        ]
    };
    let (a, b, c, d) = (
        read(ix0, iy0),
        read(ix1, iy0),
        read(ix0, iy1),
        read(ix1, iy1),
    );
    let mut out = [0u8; 4];
    for ch in 0..4 {
        let top = a[ch] * (256 - fx) + b[ch] * fx;
        let bot = c[ch] * (256 - fx) + d[ch] * fx;
        out[ch] = ((top * (256 - fy) + bot * fy + 32768) >> 16).min(255) as u8;
    }
    out
}

fn blend_pixel(dst: &mut [u8], src: [u8; 4]) {
    let a = u32::from(src[3]);
    if a == 0 {
        return;
    }
    if a == 255 {
        dst[0..4].copy_from_slice(&[src[0], src[1], src[2], 255]);
        return;
    }
    let inv = 255 - a;
    for ch in 0..3 {
        dst[ch] = ((u32::from(src[ch]) * a + u32::from(dst[ch]) * inv + 127) / 255) as u8;
    }
    dst[3] = 255;
}

fn modulate_bgra(tex: [u8; 4], tint: [u8; 4]) -> [u8; 4] {
    [
        ((u32::from(tex[0]) * u32::from(tint[0]) + 127) / 255) as u8,
        ((u32::from(tex[1]) * u32::from(tint[1]) + 127) / 255) as u8,
        ((u32::from(tex[2]) * u32::from(tint[2]) + 127) / 255) as u8,
        ((u32::from(tex[3]) * u32::from(tint[3]) + 127) / 255) as u8,
    ]
}

/// CPU software rasterizer for [`Canvas::draw_sprites`](super::Canvas::draw_sprites).
pub(super) fn rasterize_sprites(
    pixels: &mut [u8],
    stride: usize,
    clip: (i32, i32, i32, i32),
    bitmap: &Bitmap,
    sprites: &[Sprite],
) {
    let (bw, bh) = (bitmap.width(), bitmap.height());
    if bw == 0 || bh == 0 {
        return;
    }
    for sp in sprites {
        if sp.tint.a() == 0
            || !sp.dst.x.is_finite()
            || !sp.dst.y.is_finite()
            || !sp.dst.w.is_finite()
            || !sp.dst.h.is_finite()
            || sp.dst.w <= 0.0
            || sp.dst.h <= 0.0
        {
            continue;
        }
        let Some((sx, sy, sw, sh)) = sprite_src_rect(sp, bw, bh) else {
            continue;
        };
        let Some(inv) = sp.transform.invert() else {
            continue;
        };
        let aabb = sp.transform.map_rect(sp.dst);
        let x0 = (libm::floorf(aabb.x) as i32).max(clip.0);
        let y0 = (libm::floorf(aabb.y) as i32).max(clip.1);
        let x1 = (libm::ceilf(aabb.x + aabb.w) as i32).min(clip.2);
        let y1 = (libm::ceilf(aabb.y + aabb.h) as i32).min(clip.3);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let min_x = (libm::floorf(sx) as i32).clamp(0, bw as i32 - 1);
        let min_y = (libm::floorf(sy) as i32).clamp(0, bh as i32 - 1);
        let max_x = ((libm::ceilf(sx + sw) as i32) - 1).clamp(min_x, bw as i32 - 1);
        let max_y = ((libm::ceilf(sy + sh) as i32) - 1).clamp(min_y, bh as i32 - 1);
        let tint = sp.tint.as_bgra_bytes();

        for ry in y0..y1 {
            let row_off = ry as usize * stride;
            for rx in x0..x1 {
                let local = inv.map_point(Point::new(rx as f32 + 0.5, ry as f32 + 0.5));
                let tx = (local.x - sp.dst.x) / sp.dst.w;
                let ty = (local.y - sp.dst.y) / sp.dst.h;
                if !(0.0..=1.0).contains(&tx) || !(0.0..=1.0).contains(&ty) {
                    continue;
                }
                let u = sx + tx * sw - 0.5;
                let v = sy + ty * sh - 0.5;
                let tex = sample_bilinear_clamped(bitmap, u, v, min_x, min_y, max_x, max_y);
                let out = modulate_bgra(tex, tint);
                blend_pixel(&mut pixels[row_off + rx as usize * 4..][..4], out);
            }
        }
    }
}

fn edge_fn(a: Point, b: Point, p: Point) -> f32 {
    (p.x - a.x) * (b.y - a.y) - (p.y - a.y) * (b.x - a.x)
}

fn is_top_left(a: Point, b: Point) -> bool {
    let dy = b.y - a.y;
    let dx = b.x - a.x;
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

/// CPU software rasterizer for [`Canvas::draw_mesh`](super::Canvas::draw_mesh).
pub(super) fn rasterize_mesh(
    pixels: &mut [u8],
    stride: usize,
    clip: (i32, i32, i32, i32),
    vertices: &[Vertex2D],
    indices: &[u32],
    texture: Option<&Bitmap>,
) {
    let tex_dims = texture
        .and_then(|b| (b.width() > 0 && b.height() > 0).then_some((b, b.width(), b.height())));
    for &tri in indices.as_chunks::<3>().0 {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            vertices.get(tri[0] as usize),
            vertices.get(tri[1] as usize),
            vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        if ![v0.pos.x, v0.pos.y, v1.pos.x, v1.pos.y, v2.pos.x, v2.pos.y]
            .iter()
            .all(|v| v.is_finite())
        {
            continue;
        }
        let (v0, v1, v2) = {
            let area = edge_fn(v0.pos, v1.pos, v2.pos);
            if area.abs() < 1e-6 {
                continue;
            }
            // Normalize to positive-area winding so top-left rule is consistent.
            if area < 0.0 {
                (v0, v2, v1)
            } else {
                (v0, v1, v2)
            }
        };
        let area = edge_fn(v0.pos, v1.pos, v2.pos);
        let inv_area = 1.0 / area;

        let x0 = (libm::floorf(v0.pos.x.min(v1.pos.x).min(v2.pos.x)) as i32).max(clip.0);
        let y0 = (libm::floorf(v0.pos.y.min(v1.pos.y).min(v2.pos.y)) as i32).max(clip.1);
        let x1 = (libm::ceilf(v0.pos.x.max(v1.pos.x).max(v2.pos.x)) as i32).min(clip.2);
        let y1 = (libm::ceilf(v0.pos.y.max(v1.pos.y).max(v2.pos.y)) as i32).min(clip.3);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }

        let tl0 = is_top_left(v1.pos, v2.pos);
        let tl1 = is_top_left(v2.pos, v0.pos);
        let tl2 = is_top_left(v0.pos, v1.pos);
        let c0 = v0.color.as_bgra_bytes().map(f32::from);
        let c1 = v1.color.as_bgra_bytes().map(f32::from);
        let c2 = v2.color.as_bgra_bytes().map(f32::from);

        for ry in y0..y1 {
            let row_off = ry as usize * stride;
            let py = ry as f32 + 0.5;
            for rx in x0..x1 {
                let p = Point::new(rx as f32 + 0.5, py);
                let w0 = edge_fn(v1.pos, v2.pos, p);
                let w1 = edge_fn(v2.pos, v0.pos, p);
                let w2 = edge_fn(v0.pos, v1.pos, p);
                let inside = (w0 > 0.0 || (w0 == 0.0 && tl0))
                    && (w1 > 0.0 || (w1 == 0.0 && tl1))
                    && (w2 > 0.0 || (w2 == 0.0 && tl2));
                if !inside {
                    continue;
                }
                let (b0, b1, b2) = (w0 * inv_area, w1 * inv_area, w2 * inv_area);
                let mut col = [0u8; 4];
                for ch in 0..4 {
                    col[ch] =
                        (c0[ch] * b0 + c1[ch] * b1 + c2[ch] * b2 + 0.5).clamp(0.0, 255.0) as u8;
                }
                let out = if let Some((bmp, bw, bh)) = tex_dims {
                    let u = (v0.uv.x * b0 + v1.uv.x * b1 + v2.uv.x * b2) * bw as f32 - 0.5;
                    let v = (v0.uv.y * b0 + v1.uv.y * b1 + v2.uv.y * b2) * bh as f32 - 0.5;
                    let tex =
                        sample_bilinear_clamped(bmp, u, v, 0, 0, bw as i32 - 1, bh as i32 - 1);
                    modulate_bgra(tex, col)
                } else {
                    col
                };
                blend_pixel(&mut pixels[row_off + rx as usize * 4..][..4], out);
            }
        }
    }
}
