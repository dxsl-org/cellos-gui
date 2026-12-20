// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pooled scratch `Bgra8Unorm` textures for rounded clip snapshots, opacity
//! snapshots, offscreen rotated layers and `scroll_rect`.

use std::collections::BTreeMap;

use crate::device::Gpu;

/// Maximum bytes retained across free pooled scratch textures (64 MiB).
const POOL_BUDGET_BYTES: usize = 64 << 20;

/// One pooled `Bgra8Unorm` texture usable as render target, copy source/dest
/// and sampled input.
pub struct ScratchTex {
    /// Underlying `wgpu::Texture`.
    pub texture: wgpu::Texture,
    /// Default `Bgra8Unorm` view.
    pub view: wgpu::TextureView,
    /// Bucketed width in pixels.
    pub width: u32,
    /// Bucketed height in pixels.
    pub height: u32,
}

impl ScratchTex {
    fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// Power-of-two bucketed pool of scratch textures.
///
/// Textures retired during an unsubmitted frame stay in `in_flight` until
/// `reclaim_after_submit()` is called, preventing mid-encoder overwrites.
pub struct ScratchPool {
    free: BTreeMap<(u32, u32), Vec<ScratchTex>>,
    in_flight: Vec<ScratchTex>,
    free_bytes: usize,
}

impl ScratchPool {
    /// Create an empty scratch texture pool.
    pub fn new() -> Self {
        Self {
            free: BTreeMap::new(),
            in_flight: Vec::new(),
            free_bytes: 0,
        }
    }

    /// Acquire a texture of at least `width × height` pixels.
    pub fn acquire(&mut self, gpu: &Gpu, width: u32, height: u32) -> ScratchTex {
        let max_dim = gpu.max_texture_dimension_2d();
        let bw = width.max(16).next_power_of_two().min(max_dim);
        let bh = height.max(16).next_power_of_two().min(max_dim);
        if let Some(list) = self.free.get_mut(&(bw, bh)) {
            if let Some(tex) = list.pop() {
                self.free_bytes = self.free_bytes.saturating_sub(tex.bytes());
                return tex;
            }
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lipos-wgpu scratch"),
            size: wgpu::Extent3d {
                width: bw,
                height: bh,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        ScratchTex {
            texture,
            view,
            width: bw,
            height: bh,
        }
    }

    /// Return `tex` to the pool once the current command submission completes.
    pub fn retire(&mut self, tex: ScratchTex) {
        self.in_flight.push(tex);
    }

    /// Move all retired textures back into the free buckets after a submit.
    pub fn reclaim_after_submit(&mut self) {
        for tex in self.in_flight.drain(..) {
            let bytes = tex.bytes();
            if self.free_bytes + bytes <= POOL_BUDGET_BYTES {
                self.free_bytes += bytes;
                self.free
                    .entry((tex.width, tex.height))
                    .or_default()
                    .push(tex);
            }
        }
    }
}
