// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`GpuRenderer`]: persistent `Bgra8Unorm` frame texture + `Renderer` impl.

use std::rc::Rc;

use lipos::layout::Rect;
use lipos::render::{clipped_damage, Canvas, Renderer};

use crate::atlas::GlyphAtlasGpu;
use crate::batch::{FrameStream, PipelineState};
use crate::bitmaps::BitmapCache;
use crate::canvas::GpuCanvas;
use crate::device::Gpu;
use crate::headless::read_texture_bgra;
use crate::stack::ScratchPool;

/// Shared mutable GPU caches and pipeline owned by [`GpuRenderer`].
pub struct RenderState {
    /// Shared `wgpu` device and queue.
    pub gpu: Rc<Gpu>,
    /// Instanced ubershader pipeline and `data_tex`.
    pub pipeline: PipelineState,
    /// Scratch texture pool for snapshots, layers and scroll.
    pub pool: ScratchPool,
    /// `R8Unorm` monochrome glyph atlas.
    pub mask_atlas: GlyphAtlasGpu,
    /// `Bgra8Unorm` colour-glyph atlas.
    pub color_atlas: GlyphAtlasGpu,
    /// Version-aware bitmap texture cache + CPU `MipCache`.
    pub bitmaps: BitmapCache,
}

/// Persistent frame texture and views (`Bgra8Unorm` for drawing,
/// `Bgra8UnormSrgb` for sRGB swapchain presentation).
struct FrameTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    view_srgb: wgpu::TextureView,
}

impl FrameTarget {
    fn new(gpu: &Gpu, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lipos-wgpu frame"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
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
            view_formats: &[wgpu::TextureFormat::Bgra8UnormSrgb],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Bgra8Unorm),
            ..Default::default()
        });
        let view_srgb = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Bgra8UnormSrgb),
            ..Default::default()
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lipos-wgpu frame clear"),
            });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lipos-wgpu frame clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        gpu.queue.submit([encoder.finish()]);
        Self {
            texture,
            view,
            view_srgb,
        }
    }
}

/// GPU [`Renderer`] backed by a persistent `Bgra8Unorm` frame texture.
pub struct GpuRenderer {
    size: (u32, u32),
    target: FrameTarget,
    state: RenderState,
    stream: FrameStream,
    rendered: bool,
}

impl GpuRenderer {
    /// Create a headless GPU renderer of `size` (`(width, height)` in pixels),
    /// accepting software adapters such as lavapipe/WARP.
    pub fn headless(size: (u32, u32)) -> Result<Self, String> {
        let gpu = Rc::new(Gpu::headless()?);
        Ok(Self::new(gpu, size))
    }

    /// Create a GPU renderer over an existing shared [`Gpu`] device.
    pub fn new(gpu: Rc<Gpu>, (width, height): (u32, u32)) -> Self {
        let target = FrameTarget::new(&gpu, width, height);
        let pipeline = PipelineState::new(&gpu);
        let state = RenderState {
            gpu,
            pipeline,
            pool: ScratchPool::new(),
            mask_atlas: GlyphAtlasGpu::new(
                wgpu::TextureFormat::R8Unorm,
                1,
                1_000_000_000,
                "lipos-wgpu mask atlas",
            ),
            color_atlas: GlyphAtlasGpu::new(
                wgpu::TextureFormat::Bgra8Unorm,
                4,
                2_000_000_000,
                "lipos-wgpu color atlas",
            ),
            bitmaps: BitmapCache::new(3_000_000_000),
        };
        Self {
            size: (width, height),
            target,
            state,
            stream: FrameStream::new(),
            rendered: false,
        }
    }

    /// The underlying shared GPU device.
    pub fn gpu(&self) -> &Rc<Gpu> {
        &self.state.gpu
    }

    /// Whether a surface of `width × height` fits this GPU's 2D texture limit.
    pub fn fits(&self, width: u32, height: u32) -> bool {
        let max = self.state.gpu.max_texture_dimension_2d();
        width <= max && height <= max
    }

    /// Resize the persistent frame texture; returns `true` if the dimensions
    /// changed (caller must repaint the full surface).
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        if self.size == (width, height) {
            return false;
        }
        self.size = (width, height);
        self.target = FrameTarget::new(&self.state.gpu, width, height);
        self.rendered = false;
        true
    }

    /// Linear/Unorm view of the persistent frame texture (`Bgra8Unorm`).
    pub fn frame_view(&self) -> &wgpu::TextureView {
        &self.target.view
    }

    /// sRGB view of the persistent frame texture (`Bgra8UnormSrgb`) for
    /// 1:1 presentation onto sRGB swapchain surfaces without double encoding.
    pub fn frame_view_srgb(&self) -> &wgpu::TextureView {
        &self.target.view_srgb
    }

    /// `true` once after [`Renderer::render`] has drawn into the frame texture
    /// since the previous call (lets presenters skip idle frames).
    pub fn take_rendered(&mut self) -> bool {
        std::mem::take(&mut self.rendered)
    }

    /// Register an external `Bgra8Unorm` GPU texture (with `TEXTURE_BINDING`)
    /// under `bitmap_id` so Lipos widgets (`Image`, `draw_bitmap`, `draw_sprites`,
    /// `draw_mesh`) composite it zero-copy directly from VRAM.
    pub fn register_external_texture(&mut self, bitmap_id: u64, texture: wgpu::Texture) {
        self.state.bitmaps.register_external(bitmap_id, texture);
    }

    /// Unregister a previously registered external GPU texture.
    pub fn unregister_external_texture(&mut self, bitmap_id: u64) {
        self.state.bitmaps.unregister_external(bitmap_id);
    }

    /// Read back the current frame pixels as tightly packed BGRA bytes
    /// (`width * height * 4`).
    pub fn read_bgra(&self) -> Vec<u8> {
        read_texture_bgra(
            &self.state.gpu,
            &self.target.texture,
            self.size.0,
            self.size.1,
        )
    }
}

impl Renderer for GpuRenderer {
    fn render(&mut self, damage: Option<Rect>, draw: &mut dyn FnMut(&mut dyn Canvas)) {
        let (w, h) = self.size;
        if w == 0 || h == 0 || self.state.gpu.has_failed() {
            return;
        }
        let damage_scissor = match damage {
            None => (0, 0, w as i32, h as i32),
            Some(rect) => match clipped_damage(rect, w, h) {
                Some(r) => (r.x, r.y, r.x + r.w as i32, r.y + r.h as i32),
                None => return,
            },
        };
        self.state.mask_atlas.begin_frame();
        self.state.color_atlas.begin_frame();
        self.state.bitmaps.begin_frame();
        self.stream.clear();
        self.state.pipeline.data_tex.clear();
        {
            let mut canvas = GpuCanvas::new(
                &mut self.state,
                &self.target.texture,
                &self.target.view,
                (w, h),
                w,
                h,
                damage_scissor,
                &mut self.stream,
            );
            draw(&mut canvas);
        }
        self.stream.submit(
            &self.state.gpu,
            &mut self.state.pipeline,
            &self.target.view,
            w,
            h,
        );
        self.state.pool.reclaim_after_submit();
        self.state.mask_atlas.clear_ephemeral();
        self.state.color_atlas.clear_ephemeral();
        self.state.bitmaps.after_submit();
        if !self.state.gpu.has_failed() {
            self.rendered = true;
        }
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}
