// SPDX-License-Identifier: MIT OR Apache-2.0
//! The GPU presenter (feature `gpu`): the damaged rows of Lipos's BGRA back
//! buffer go to a texture as they are (no per-pixel conversion), and each
//! present draws that texture 1:1 over the window with one triangle. The
//! texture keeps the whole frame, so what the surface hands out (any age)
//! is drawn in full from it. Nothing damaged ⇒ no GPU work.
//!
//! One device serves every window of the thread (`present_gpu_device`).

use std::rc::Rc;

use lipos::render::{BufferTarget, PixelRect, SharedTarget};
use winit::window::Window;

use crate::present::{resize_back, Present};
use crate::present_gpu_device::{check_software, make_surface, Gpu, SHARED};
use crate::present_gpu_texture::{frame, pick_format, upload, Frame};

/// Presents through a GPU surface. Fields drop in order: the surface goes
/// before the window it was made for.
pub struct GpuPresenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    frame: Frame,
    pipeline: wgpu::RenderPipeline,
    gpu: Rc<Gpu>,
    back: SharedTarget<BufferTarget>,
    size: (u32, u32),
    /// The last present was skipped (surface busy or hidden): draw again
    /// next time even with nothing damaged.
    stale: bool,
    /// The texture was just made: the next present uploads the whole frame.
    fresh: bool,
    window: Rc<Window>,
}

impl GpuPresenter {
    /// Errors: no adapter, device or surface for `window`, or only a
    /// software adapter and `software` is false.
    pub fn new(
        window: &Rc<Window>,
        back: &SharedTarget<BufferTarget>,
        software: bool,
    ) -> Result<Self, String> {
        let shared = SHARED.with(|s| s.borrow().upgrade());
        let instance = shared
            .as_ref()
            .map_or_else(Gpu::instance, |g| g.instance.clone());
        let surface = make_surface(&instance, window)?;
        let gpu = match shared {
            Some(gpu) if gpu.adapter.is_surface_supported(&surface) => gpu,
            Some(_) => return Err(String::from("the GPU cannot draw to this window")),
            None => {
                let gpu = Rc::new(Gpu::new(instance, Some(&surface), software)?);
                SHARED.with(|s| *s.borrow_mut() = Rc::downgrade(&gpu));
                gpu
            }
        };
        check_software(&gpu.adapter, software)?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = pick_format(&caps.formats).ok_or("the surface has no 8-bit RGB format")?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: Vec::new(),
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        let pipeline = crate::present_gpu_pipeline::pipeline(&gpu.device, format);
        let frame = frame(&gpu, &pipeline, (1, 1), format);
        Ok(Self {
            surface,
            config,
            frame,
            pipeline,
            gpu,
            back: back.clone(),
            size: (0, 0),
            stale: false,
            fresh: true,
            window: window.clone(),
        })
    }

    /// Upload `rects` (the whole frame when the texture is new) and draw.
    fn show(&mut self, rects: &[PixelRect]) -> Result<bool, String> {
        {
            let back = self.back.borrow();
            let full = [PixelRect {
                x: 0,
                y: 0,
                w: self.size.0,
                h: self.size.1,
            }];
            let rects = if std::mem::take(&mut self.fresh) {
                &full[..]
            } else {
                rects
            };
            for &rect in rects {
                upload(
                    &self.gpu.queue,
                    &self.frame.texture,
                    back.pixels(),
                    self.size,
                    rect,
                );
            }
        }
        self.draw()
    }

    /// Draw the frame texture to the window; `false` when the surface had
    /// no image to give (the frame is drawn again later).
    fn draw(&mut self) -> Result<bool, String> {
        use wgpu::CurrentSurfaceTexture as Got;
        let mut got = self.surface.get_current_texture();
        if matches!(got, Got::Outdated | Got::Lost) {
            self.surface.configure(&self.gpu.device, &self.config);
            got = self.surface.get_current_texture();
        }
        if matches!(got, Got::Lost) {
            // Reconfiguring does not bring a lost surface back: make anew.
            self.surface = make_surface(&self.gpu.instance, &self.window)?;
            self.surface.configure(&self.gpu.device, &self.config);
            got = self.surface.get_current_texture();
        }
        let (texture, suboptimal) = match got {
            Got::Success(t) => (t, false),
            Got::Suboptimal(t) => (t, true),
            // Shown again: the window system sends a redraw then.
            Got::Occluded => {
                self.stale = true;
                return Ok(false);
            }
            Got::Timeout | Got::Outdated | Got::Lost => {
                self.stale = true;
                self.window.request_redraw();
                return Ok(false);
            }
            Got::Validation => return Err(String::from("GPU surface validation error")),
        };
        self.stale = false;
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.frame.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.gpu.queue.submit([encoder.finish()]);
        // See `SoftPresenter::copy_out`: only right before a commit.
        self.window.pre_present_notify();
        self.gpu.queue.present(texture);
        if suboptimal {
            self.surface.configure(&self.gpu.device, &self.config);
        }
        Ok(true)
    }
}

impl Present for GpuPresenter {
    fn fits(&self, width: u32, height: u32) -> bool {
        let max = self.gpu.device.limits().max_texture_dimension_2d;
        width <= max && height <= max
    }

    fn resize(&mut self, width: u32, height: u32) -> bool {
        if !resize_back(&self.back, &mut self.size, width, height) {
            return false;
        }
        (self.config.width, self.config.height) = self.size;
        self.surface.configure(&self.gpu.device, &self.config);
        self.frame = frame(&self.gpu, &self.pipeline, self.size, self.config.format);
        self.fresh = true;
        true
    }

    fn present(&mut self) -> Result<bool, String> {
        let rects = self.back.borrow_mut().take_damage_rects();
        if rects.is_empty() && !self.fresh {
            return if self.stale { self.draw() } else { Ok(false) };
        }
        self.show(&rects)
    }

    /// The texture holds the whole frame already: only what changed goes up.
    fn present_all(&mut self) -> Result<bool, String> {
        let rects = self.back.borrow_mut().take_damage_rects();
        self.show(&rects)
    }
}
