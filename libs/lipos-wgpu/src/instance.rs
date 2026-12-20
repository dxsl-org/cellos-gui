// SPDX-License-Identifier: MIT OR Apache-2.0
//! Per-draw instance payload serialized without `unsafe` code.

use lipos::render::Color;
use lipos_raster::RoundRect;

use crate::paint::EncodedPaint;

/// Solid axis-aligned rectangle.
pub const KIND_RECT: u32 = 0;
/// 1 px anti-aliased Xiaolin Wu line segment.
pub const KIND_WU_LINE: u32 = 1;
/// Filled or stroked rounded rectangle with solid/linear/radial paint.
pub const KIND_RRECT: u32 = 2;
/// Anti-aliased wide line segment with round caps (`stroke_line`).
pub const KIND_WIDE_LINE: u32 = 3;
/// Soft drop shadow (`draw_shadow` with `spread > 0`).
pub const KIND_SHADOW: u32 = 4;
/// Restore saved corner pixels outside a rounded clip (`pop_clip`).
pub const KIND_RESTORE_CLIP: u32 = 5;
/// Blend saved pixels back for an opacity group (`pop_opacity`).
pub const KIND_RESTORE_OPACITY: u32 = 6;
/// Monochrome R8 glyph mask from `mask_tex`.
pub const KIND_GLYPH: u32 = 7;
/// Premultiplied BGRA colour glyph from `color_tex`.
pub const KIND_COLOR_GLYPH: u32 = 8;
/// Filtered BGRA bitmap from `color_tex` (exact `resample::sample` port).
pub const KIND_BITMAP: u32 = 9;
/// Premultiplied offscreen layer composite (`paint_layer` rotation/skew).
pub const KIND_LAYER_COMPOSITE: u32 = 10;
/// Y-banded analytic coverage vector path (`fill_path` / `stroke_path`).
pub const KIND_PATH_BAND: u32 = 11;
/// Batched affine-transformed, tinted sprite (`draw_sprites`).
pub const KIND_SPRITE: u32 = 12;

/// Byte size of one serialized [`Instance`].
pub const INSTANCE_BYTES: usize = 96;

/// One instanced draw call in the ubershader stream.
///
/// Uses 6 `vec4` vertex attributes (well within the 16-attribute and
/// 15-varying downlevel limits).
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    /// Pixel bounding box `[x0, y0, x1, y1]` (or sprite `dst` rect).
    pub quad: [f32; 4],
    /// Straight RGBA color in `0.0..=1.0`.
    pub color: [f32; 4],
    /// Primary shape geometry `[x, y, w, h]` or line/layer parameters.
    pub geom: [f32; 4],
    /// Corner radii `[tl, tr, br, bl]` or auxiliary floats.
    pub radii: [f32; 4],
    /// Extra per-kind floats (Wu line parameters, stroke width, shadow, UV).
    pub extra: [f32; 4],
    /// `[kind, aux0, aux1, aux2]`.
    pub flags: [u32; 4],
}

impl Instance {
    /// Convert a Lipos BGRA [`Color`] into straight RGBA floats (`0..=1`).
    pub fn rgba(color: Color) -> [f32; 4] {
        [
            f32::from(color.r()) / 255.0,
            f32::from(color.g()) / 255.0,
            f32::from(color.b()) / 255.0,
            f32::from(color.a()) / 255.0,
        ]
    }

    /// Solid rectangle instance.
    pub fn rect(x: i32, y: i32, w: u32, h: u32, color: Color) -> Self {
        let (x0, y0) = (x as f32, y as f32);
        let (x1, y1) = (x0 + w as f32, y0 + h as f32);
        Self {
            quad: [x0, y0, x1, y1],
            color: Self::rgba(color),
            geom: [0.0; 4],
            radii: [0.0; 4],
            extra: [0.0; 4],
            flags: [KIND_RECT, 0, 0, 0],
        }
    }

    /// Xiaolin Wu 1 px anti-aliased line instance.
    #[allow(clippy::too_many_arguments)]
    pub fn wu_line(
        quad: [f32; 4],
        color: Color,
        first: i32,
        last: i32,
        v_at_first: f32,
        slope: f32,
        steep: bool,
    ) -> Self {
        Self {
            quad,
            color: Self::rgba(color),
            geom: [0.0; 4],
            radii: [0.0; 4],
            extra: [first as f32, last as f32, v_at_first, slope],
            flags: [KIND_WU_LINE, u32::from(steep), u32::from(color.a()), 0],
        }
    }

    /// Filled (`stroke_w == 0`) or stroked (`stroke_w > 0`) rounded rectangle.
    pub fn rrect(shape: &RoundRect, stroke_w: u32, paint: EncodedPaint) -> Self {
        let (x0, y0) = (shape.x as f32, shape.y as f32);
        let (w, h) = (shape.w as f32, shape.h as f32);
        Self {
            quad: [x0, y0, x0 + w, y0 + h],
            color: paint.color,
            geom: [x0, y0, w, h],
            radii: clamped_radii(shape),
            extra: [stroke_w as f32, 0.0, 0.0, 0.0],
            flags: [KIND_RRECT, paint.mode, paint.data_offset, paint.stop_count],
        }
    }

    /// Wide round-capped line segment (`stroke_line`).
    pub fn wide_line(quad: [f32; 4], a: [f32; 2], b: [f32; 2], width: f32, color: Color) -> Self {
        Self {
            quad,
            color: Self::rgba(color),
            geom: [a[0], a[1], b[0], b[1]],
            radii: [0.0; 4],
            extra: [width, 0.0, 0.0, 0.0],
            flags: [KIND_WIDE_LINE, u32::from(color.a()), 0, 0],
        }
    }

    /// Blurred drop shadow (`spread > 0`).
    pub fn shadow(
        shape: &RoundRect,
        offset_x: i32,
        offset_y: i32,
        spread: u32,
        color: Color,
    ) -> Self {
        let s = spread as f32;
        let ox = offset_x as f32;
        let oy = offset_y as f32;
        let (x0, y0) = (shape.x as f32, shape.y as f32);
        let (w, h) = (shape.w as f32, shape.h as f32);
        Self {
            quad: [x0 + ox - s, y0 + oy - s, x0 + ox + w + s, y0 + oy + h + s],
            color: Self::rgba(color),
            geom: [x0, y0, w, h],
            radii: clamped_radii(shape),
            extra: [ox, oy, s, 0.0],
            flags: [KIND_SHADOW, u32::from(color.a()), 0, 0],
        }
    }

    /// Restore corner-box pixels outside `shape` on rounded `pop_clip`.
    pub fn restore_clip(shape: &RoundRect, box_rect: (i32, i32, i32, i32)) -> Self {
        Self {
            quad: [
                box_rect.0 as f32,
                box_rect.1 as f32,
                box_rect.2 as f32,
                box_rect.3 as f32,
            ],
            color: [0.0; 4],
            geom: [
                shape.x as f32,
                shape.y as f32,
                shape.w as f32,
                shape.h as f32,
            ],
            radii: clamped_radii(shape),
            extra: [box_rect.0 as f32, box_rect.1 as f32, 0.0, 0.0],
            flags: [KIND_RESTORE_CLIP, 0, 0, 0],
        }
    }

    /// Blend saved clip pixels back with `inv_alpha = 1 - alpha` on `pop_opacity`.
    pub fn restore_opacity(box_rect: (i32, i32, i32, i32), inv_alpha: f32) -> Self {
        Self {
            quad: [
                box_rect.0 as f32,
                box_rect.1 as f32,
                box_rect.2 as f32,
                box_rect.3 as f32,
            ],
            color: [0.0; 4],
            geom: [box_rect.0 as f32, box_rect.1 as f32, 0.0, 0.0],
            radii: [0.0; 4],
            extra: [inv_alpha, 0.0, 0.0, 0.0],
            flags: [KIND_RESTORE_OPACITY, 0, 0, 0],
        }
    }

    /// Monochrome glyph quad reading from `mask_tex` at `(u, v)`.
    pub fn glyph(x: i32, y: i32, w: u32, h: u32, u: u32, v: u32, color: Color) -> Self {
        let (x0, y0) = (x as f32, y as f32);
        Self {
            quad: [x0, y0, x0 + w as f32, y0 + h as f32],
            color: Self::rgba(color),
            geom: [x0, y0, u as f32, v as f32],
            radii: [0.0; 4],
            extra: [0.0; 4],
            flags: [KIND_GLYPH, u32::from(color.a()), 0, 0],
        }
    }

    /// Colour glyph quad reading premultiplied BGRA from `color_tex` at `(u, v)`.
    pub fn color_glyph(x: i32, y: i32, w: u32, h: u32, u: u32, v: u32, opacity: u8) -> Self {
        let (x0, y0) = (x as f32, y as f32);
        Self {
            quad: [x0, y0, x0 + w as f32, y0 + h as f32],
            color: [1.0; 4],
            geom: [x0, y0, u as f32, v as f32],
            radii: [0.0; 4],
            extra: [0.0; 4],
            flags: [KIND_COLOR_GLYPH, u32::from(opacity), 0, 0],
        }
    }

    /// Bitmap quad reading from `color_tex` (`src_w × src_h`) into `(x, y, dst_w, dst_h)`.
    pub fn bitmap(x: i32, y: i32, dst_w: u32, dst_h: u32, src_w: u32, src_h: u32) -> Self {
        let (x0, y0) = (x as f32, y as f32);
        Self {
            quad: [x0, y0, x0 + dst_w as f32, y0 + dst_h as f32],
            color: [1.0; 4],
            geom: [x0, y0, dst_w as f32, dst_h as f32],
            radii: [0.0; 4],
            extra: [src_w as f32, src_h as f32, 0.0, 0.0],
            flags: [KIND_BITMAP, src_w, src_h, 0],
        }
    }

    /// Offscreen rotated/skewed layer composite reading `to_layer` from `data_tex`
    /// at `data_offset` (`[a, b, c, d]` and `[e, f, bounds.x, bounds.y]`).
    pub fn layer_composite(
        clip_ints: (i32, i32, i32, i32),
        layer_w: u32,
        layer_h: u32,
        scale: f32,
        opacity: f32,
        data_offset: u32,
    ) -> Self {
        Self {
            quad: [
                clip_ints.0 as f32,
                clip_ints.1 as f32,
                clip_ints.2 as f32,
                clip_ints.3 as f32,
            ],
            color: [1.0; 4],
            geom: [layer_w as f32, layer_h as f32, scale, opacity],
            radii: [0.0; 4],
            extra: [0.0; 4],
            flags: [KIND_LAYER_COMPOSITE, data_offset, layer_w, layer_h],
        }
    }
    /// One horizontal Y-band of directed path edges stored in `data_tex`.
    pub fn path_band(
        quad: [f32; 4],
        paint: EncodedPaint,
        seg_offset: u32,
        seg_count: u32,
        even_odd: bool,
    ) -> Self {
        let packed =
            (paint.mode & 0x3) | (u32::from(even_odd) << 2) | ((paint.stop_count & 0xFF) << 3);
        Self {
            quad,
            color: paint.color,
            geom: [
                (paint.data_offset & 0xFFFF) as f32,
                (paint.data_offset >> 16) as f32,
                0.0,
                0.0,
            ],
            radii: [0.0; 4],
            extra: [0.0; 4],
            flags: [KIND_PATH_BAND, packed, seg_offset, seg_count],
        }
    }

    /// One affine-transformed sprite from `color_tex` (`bw × bh`) sampling
    /// `src = (sx, sy, sw, sh)` into `dst` modulated by `tint`.
    #[allow(clippy::too_many_arguments)]
    pub fn sprite(
        dst: [f32; 4],
        affine: [f32; 6],
        src: (f32, f32, f32, f32),
        bw: u32,
        bh: u32,
        tint: Color,
    ) -> Self {
        Self {
            quad: dst,
            color: Self::rgba(tint),
            geom: [affine[0], affine[1], affine[2], affine[3]],
            radii: [affine[4], affine[5], src.0, src.1],
            extra: [src.2, src.3, 0.0, 0.0],
            flags: [KIND_SPRITE, bw, bh, 0],
        }
    }

    /// Append the 96-byte native-endian representation to `out`.
    pub fn write_bytes(&self, out: &mut Vec<u8>) {
        for v in self.quad {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.color {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.geom {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.radii {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.extra {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.flags {
            out.extend_from_slice(&v.to_ne_bytes());
        }
    }

    /// Vertex buffer layout matching `shader.wgsl`.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 6] = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 3,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 64,
                shader_location: 4,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32x4,
                offset: 80,
                shader_location: 5,
            },
        ];
        wgpu::VertexBufferLayout {
            array_stride: INSTANCE_BYTES as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

fn clamped_radii(shape: &RoundRect) -> [f32; 4] {
    let cap = (shape.w / 2).min(shape.h / 2);
    [
        shape.radii.top_left.min(cap) as f32,
        shape.radii.top_right.min(cap) as f32,
        shape.radii.bottom_right.min(cap) as f32,
        shape.radii.bottom_left.min(cap) as f32,
    ]
}
