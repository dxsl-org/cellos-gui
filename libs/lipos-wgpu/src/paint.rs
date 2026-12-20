// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dynamic `Rgba32Float` parameter texture (`data_tex`) and [`Paint`] encoding
//! for linear/radial gradients and arbitrary per-draw float data.

use lipos::layout::Rect;
use lipos::render::{GradientStop, Paint};

use crate::device::Gpu;
use crate::instance::Instance;

/// Fixed width (in texels) of the 2D `Rgba32Float` parameter texture.
pub const DATA_TEX_WIDTH: u32 = 1024;

/// Solid color paint (`inst.color`).
pub const PAINT_SOLID: u32 = 0;
/// Linear gradient encoded in `data_tex`.
pub const PAINT_LINEAR: u32 = 1;
/// Radial gradient encoded in `data_tex`.
pub const PAINT_RADIAL: u32 = 2;

/// Encoded paint descriptor stored on an [`Instance`](crate::instance::Instance).
#[derive(Clone, Copy, Debug)]
pub struct EncodedPaint {
    /// Solid RGBA (when `mode == PAINT_SOLID`), else zeroed.
    pub color: [f32; 4],
    /// `PAINT_SOLID`, `PAINT_LINEAR`, or `PAINT_RADIAL`.
    pub mode: u32,
    /// Starting texel offset in `data_tex` (for gradients).
    pub data_offset: u32,
    /// Number of gradient stops (for gradients).
    pub stop_count: u32,
}

/// CPU-staged 2D `Rgba32Float` texture holding per-frame float parameters
/// (gradient stops, path segments, etc.) without needing storage buffers.
pub struct DataTex {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    height: u32,
    staged: Vec<[f32; 4]>,
    scratch_bytes: Vec<u8>,
}

impl DataTex {
    /// Allocate an initial `1024 × 16` `Rgba32Float` texture.
    pub fn new(gpu: &Gpu) -> Self {
        let height = 16;
        let (texture, view) = create_data_tex(&gpu.device, height);
        Self {
            texture,
            view,
            height,
            staged: Vec::with_capacity(1024),
            scratch_bytes: Vec::new(),
        }
    }

    /// Maximum number of `vec4<f32>` texels supported by `gpu` in one submit.
    pub fn max_texels(gpu: &Gpu) -> usize {
        (DATA_TEX_WIDTH as usize).saturating_mul(gpu.max_texture_dimension_2d() as usize)
    }

    /// Whether `additional` more `vec4<f32>` texels fit without exceeding
    /// `gpu`'s texture height limit.
    pub fn can_fit(&self, gpu: &Gpu, additional: usize) -> bool {
        self.staged.len().saturating_add(additional) <= Self::max_texels(gpu)
    }

    /// Clear CPU staging buffer for the next submission.
    pub fn clear(&mut self) {
        self.staged.clear();
    }

    /// Append `texels` and return their starting linear texel index.
    pub fn push(&mut self, texels: &[[f32; 4]]) -> u32 {
        let start = self.staged.len() as u32;
        self.staged.extend_from_slice(texels);
        start
    }

    /// Encode `paint` over unsnapped `rect` into `data_tex` if it is a
    /// gradient.
    pub fn encode_paint(&mut self, paint: &Paint, rect: Rect) -> EncodedPaint {
        match paint {
            Paint::Solid(c) => EncodedPaint {
                color: Instance::rgba(*c),
                mode: PAINT_SOLID,
                data_offset: 0,
                stop_count: 0,
            },
            Paint::Linear(g) => {
                let (center, dir, length) = g.params(rect);
                let offset =
                    self.push(&[[center.x, center.y, dir.x, dir.y], [length, 0.0, 0.0, 0.0]]);
                let count = self.push_stops(&g.stops);
                EncodedPaint {
                    color: [0.0; 4],
                    mode: PAINT_LINEAR,
                    data_offset: offset,
                    stop_count: count,
                }
            }
            Paint::Radial(g) => {
                let (center, reach) = g.params(rect);
                let offset = self.push(&[[center.x, center.y, reach, 0.0], [0.0; 4]]);
                let count = self.push_stops(&g.stops);
                EncodedPaint {
                    color: [0.0; 4],
                    mode: PAINT_RADIAL,
                    data_offset: offset,
                    stop_count: count,
                }
            }
            _ => EncodedPaint {
                color: [0.0; 4],
                mode: PAINT_SOLID,
                data_offset: 0,
                stop_count: 0,
            },
        }
    }

    fn push_stops(&mut self, stops: &[GradientStop]) -> u32 {
        let max_stops = stops.len().min(64);
        for s in &stops[..max_stops] {
            let c = Instance::rgba(s.color);
            self.staged.push([s.offset, 0.0, 0.0, 0.0]);
            self.staged.push(c);
        }
        max_stops as u32
    }

    /// Upload all staged texels to the GPU, resizing `texture` if needed.
    /// Returns `true` if `texture` was recreated (invalidating old views).
    pub fn upload(&mut self, gpu: &Gpu) -> bool {
        if self.staged.is_empty() {
            return false;
        }
        let rows = (self.staged.len() as u32).div_ceil(DATA_TEX_WIDTH).max(1);
        let max_h = gpu.max_texture_dimension_2d();
        let rows = rows.min(max_h);
        let mut resized = false;
        if rows > self.height {
            let new_h = rows.next_power_of_two().min(max_h);
            let (tex, view) = create_data_tex(&gpu.device, new_h);
            self.texture = tex;
            self.view = view;
            self.height = new_h;
            resized = true;
        }

        let total_texels = (rows * DATA_TEX_WIDTH) as usize;
        let used = self.staged.len().min(total_texels);
        let needed_bytes = total_texels * 16;
        self.scratch_bytes.clear();
        self.scratch_bytes.reserve(needed_bytes);
        for t in &self.staged[..used] {
            for f in t {
                self.scratch_bytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
        self.scratch_bytes.resize(needed_bytes, 0);

        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.scratch_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(DATA_TEX_WIDTH * 16),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width: DATA_TEX_WIDTH,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
        resized
    }

    /// Current view of `data_tex`.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

fn create_data_tex(device: &wgpu::Device, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lipos-wgpu data_tex"),
        size: wgpu::Extent3d {
            width: DATA_TEX_WIDTH,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}
