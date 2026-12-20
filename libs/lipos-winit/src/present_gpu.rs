// SPDX-License-Identifier: MIT OR Apache-2.0
//! The GPU presenter (feature `gpu`): presents `lipos_wgpu::GpuRenderer`'s
//! persistent frame texture 1:1 over the window with one fullscreen triangle.
//! Lipos draws directly on the GPU — zero CPU pixel rendering and zero row
//! uploads. Nothing rendered since the last present ⇒ no GPU work.
//!
//! One device serves every window of the thread (`lipos_wgpu::SHARED`).

use std::cell::RefCell;
use std::rc::Rc;

use lipos_wgpu::GpuRenderer;
use winit::window::Window;

use crate::present::Present;
use crate::present_gpu_device::{check_software, make_surface, Gpu, SHARED};
use crate::present_gpu_texture::{bind_frame_view, pick_format};

/// Presents a [`GpuRenderer`]'s persistent frame texture to a wgpu surface.
/// Fields drop in order: the surface goes before the window it was made for.
pub struct GpuPresenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    bind: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    renderer: Rc<RefCell<GpuRenderer>>,
    gpu: Rc<Gpu>,
    size: (u32, u32),
    /// The last present was skipped (surface busy or hidden): draw again
    /// next time even if nothing new was rendered.
    stale: bool,
    /// The surface was just created or resized: present once the next frame
    /// renders.
    fresh: bool,
    window: Rc<Window>,
}

impl GpuPresenter {
    /// Build a [`GpuRenderer`] and [`GpuPresenter`] sharing the thread's
    /// [`Gpu`] device. Errors: no adapter, device or surface for `window`, or
    /// only a software adapter when `software` is false.
    pub fn new(
        window: &Rc<Window>,
        software: bool,
    ) -> Result<(Rc<RefCell<GpuRenderer>>, Self), String> {
        let shared = SHARED.with(|s| s.borrow().upgrade());
        let instance = shared
            .as_ref()
            .map_or_else(Gpu::instance, |g| g.instance.clone());
        let surface = make_surface(&instance, window)?;
        let gpu = match shared {
            Some(gpu) if !gpu.has_failed() && gpu.adapter.is_surface_supported(&surface) => gpu,
            Some(gpu) if !gpu.has_failed() => {
                return Err(String::from("the GPU cannot draw to this window"))
            }
            _ => {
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
        let renderer = Rc::new(RefCell::new(GpuRenderer::new(gpu.clone(), (1, 1))));
        let bind = {
            let r = renderer.borrow();
            let view = if format.has_srgb_suffix() {
                r.frame_view_srgb()
            } else {
                r.frame_view()
            };
            bind_frame_view(&gpu.device, &pipeline, view)
        };
        let presenter = Self {
            surface,
            config,
            bind,
            pipeline,
            renderer: renderer.clone(),
            gpu,
            size: (0, 0),
            stale: false,
            fresh: true,
            window: window.clone(),
        };
        Ok((renderer, presenter))
    }

    fn rebind(&mut self) {
        let r = self.renderer.borrow();
        let view = if self.config.format.has_srgb_suffix() {
            r.frame_view_srgb()
        } else {
            r.frame_view()
        };
        self.bind = bind_frame_view(&self.gpu.device, &self.pipeline, view);
    }

    /// Blit the `GpuRenderer` frame texture to the window surface; `false`
    /// when the surface had no image to give.
    fn draw(&mut self) -> Result<bool, String> {
        use wgpu::CurrentSurfaceTexture as Got;
        if self.size.0 == 0 || self.size.1 == 0 {
            return Ok(false);
        }
        let mut got = self.surface.get_current_texture();
        if matches!(got, Got::Outdated | Got::Lost) {
            self.surface.configure(&self.gpu.device, &self.config);
            got = self.surface.get_current_texture();
        }
        if matches!(got, Got::Lost) {
            self.surface = make_surface(&self.gpu.instance, &self.window)?;
            self.surface.configure(&self.gpu.device, &self.config);
            got = self.surface.get_current_texture();
        }
        let (texture, suboptimal) = match got {
            Got::Success(t) => (t, false),
            Got::Suboptimal(t) => (t, true),
            Got::Occluded => {
                self.stale = true;
                return Ok(false);
            }
            Got::Timeout | Got::Outdated | Got::Lost => {
                self.stale = true;
                self.window.request_redraw();
                return Ok(false);
            }
            Got::Validation => {
                self.gpu.mark_failed();
                return Err(String::from("GPU surface validation error"));
            }
        };
        self.stale = false;
        self.fresh = false;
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
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.gpu.queue.submit([encoder.finish()]);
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
        self.renderer.borrow().fits(width, height)
    }

    fn device_failed(&self) -> bool {
        self.gpu.has_failed()
    }

    fn resize(&mut self, width: u32, height: u32) -> bool {
        if self.size == (width, height) {
            return false;
        }
        self.size = (width, height);
        if width == 0 || height == 0 {
            return true;
        }
        self.renderer.borrow_mut().resize(width, height);
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&self.gpu.device, &self.config);
        self.rebind();
        self.fresh = true;
        true
    }

    fn present(&mut self) -> Result<bool, String> {
        let rendered = self.renderer.borrow_mut().take_rendered();
        if !rendered && !self.stale && !self.fresh {
            return Ok(false);
        }
        self.draw()
    }

    fn present_all(&mut self) -> Result<bool, String> {
        let _ = self.renderer.borrow_mut().take_rendered();
        self.draw()
    }
}
