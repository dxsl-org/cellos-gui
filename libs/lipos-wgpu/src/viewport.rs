// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-copy custom `wgpu` render/compute viewports ([`GpuViewport`]) composited
//! directly into Lipos's widget tree without CPU readback.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use lipos::render::Texture;

use crate::bitmaps::CachedBitmap;
use crate::device::Gpu;

type GpuPainter = Box<dyn FnMut(&mut CustomPassCtx<'_>)>;
type CpuFallback = Box<dyn FnMut(&mut [u8], (u32, u32))>;

/// Context handed to a [`GpuViewport`] custom GPU painter callback.
pub struct CustomPassCtx<'a> {
    /// Logical GPU device shared with `GpuRenderer`.
    pub device: &'a wgpu::Device,
    /// Submission queue for `device`.
    pub queue: &'a wgpu::Queue,
    /// Active command encoder submitted immediately before Lipos composites the
    /// viewport texture into the UI frame.
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// Offscreen `Bgra8Unorm` target view of the viewport.
    pub target_view: &'a wgpu::TextureView,
    /// Pixel format of `target_view` (`wgpu::TextureFormat::Bgra8Unorm`).
    pub format: wgpu::TextureFormat,
    /// Physical pixel dimensions `(width, height)` of the viewport target.
    pub size: (u32, u32),
}

struct GpuTarget {
    gpu_id: u64,
    #[allow(dead_code)]
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    tex_key: u64,
    size: (u32, u32),
}

struct ViewportInner {
    id: u64,
    texture: Texture,
    size: (u32, u32),
    gpu_painter: Option<GpuPainter>,
    cpu_fallback: Option<CpuFallback>,
    gpu_target: Option<GpuTarget>,
    active_gpu: Option<(u64, Arc<AtomicBool>)>,
    gpu_dirty: bool,
}

impl ViewportInner {
    fn has_active_gpu(&self) -> bool {
        self.active_gpu
            .as_ref()
            .is_some_and(|(_, failed)| !failed.load(Ordering::Acquire))
    }
}

impl Drop for ViewportInner {
    fn drop(&mut self) {
        let id = self.id;
        let _ = VIEWPORTS.try_with(|map| {
            if let Ok(mut map) = map.try_borrow_mut() {
                map.remove(&id);
            }
        });
    }
}

thread_local! {
    static VIEWPORTS: RefCell<HashMap<u64, Weak<RefCell<ViewportInner>>>> =
        RefCell::new(HashMap::new());
    static NEXT_VP_KEY: RefCell<u64> = const { RefCell::new(4_000_000_000) };
}

fn alloc_vp_key() -> u64 {
    NEXT_VP_KEY.with(|n| {
        let mut guard = n.borrow_mut();
        let k = *guard;
        *guard += 1;
        k
    })
}

/// Zero-copy GPU-rendered viewport that integrates into any Lipos widget
/// expecting a [`Texture`] (such as `Image::texture(viewport.texture())` or
/// `Canvas::draw_bitmap` / `draw_sprites` / `draw_mesh`).
///
/// On `GpuRenderer`, the registered custom `wgpu` painter renders straight into
/// a VRAM `Bgra8Unorm` texture and Lipos composites it without copying pixels
/// through the CPU — complete with Lipos rounded clips, shadows, opacity and
/// HUD overlays on top. On the CPU renderer (or after a runtime GPU fallback),
/// the optional [`set_cpu_fallback`](Self::set_cpu_fallback) populates the
/// underlying [`Texture`] seamlessly.
#[derive(Clone)]
pub struct GpuViewport {
    inner: Rc<RefCell<ViewportInner>>,
}

impl GpuViewport {
    /// Create a new `width × height` viewport.
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let texture = Texture::new(w, h);
        let id = texture.id();
        let inner = Rc::new(RefCell::new(ViewportInner {
            id,
            texture,
            size: (w, h),
            gpu_painter: None,
            cpu_fallback: None,
            gpu_target: None,
            active_gpu: None,
            gpu_dirty: true,
        }));
        VIEWPORTS.with(|map| {
            map.borrow_mut().insert(id, Rc::downgrade(&inner));
        });
        Self { inner }
    }

    /// Underlying Lipos [`Texture`] handle for widgets such as `Image::texture`.
    pub fn texture(&self) -> Texture {
        self.inner.borrow().texture.clone()
    }

    /// Stable [`Bitmap::id`](lipos::render::Bitmap::id) identifying this viewport.
    pub fn id(&self) -> u64 {
        self.inner.borrow().id
    }

    /// Current pixel dimensions `(width, height)`.
    pub fn size(&self) -> (u32, u32) {
        self.inner.borrow().size
    }

    /// Register a custom `wgpu` render/compute pass invoked whenever this
    /// viewport is drawn on `GpuRenderer` while dirty.
    pub fn set_gpu_painter(&self, painter: impl FnMut(&mut CustomPassCtx<'_>) + 'static) {
        let mut inner = self.inner.borrow_mut();
        inner.gpu_painter = Some(Box::new(painter));
        inner.gpu_dirty = true;
    }

    /// Register a software fallback painter used when rendering on the CPU
    /// (`TargetRenderer`) or after runtime GPU fallback.
    pub fn set_cpu_fallback(&self, fallback: impl FnMut(&mut [u8], (u32, u32)) + 'static) {
        let run_now = {
            let mut inner = self.inner.borrow_mut();
            inner.cpu_fallback = Some(Box::new(fallback));
            !inner.has_active_gpu()
        };
        if run_now {
            run_cpu_fallback_unlocked(&self.inner);
        }
    }

    /// Detach from GPU mode and explicitly refresh the CPU fallback buffer
    /// (e.g. after switching to the CPU renderer).
    pub fn sync_cpu_fallback(&self) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.active_gpu = None;
            inner.gpu_target = None;
        }
        run_cpu_fallback_unlocked(&self.inner);
    }

    /// Mark the viewport dirty and notify Lipos widgets showing its [`Texture`]
    /// to repaint.
    pub fn request_redraw(&self) {
        let (run_cpu, texture) = {
            let mut inner = self.inner.borrow_mut();
            inner.gpu_dirty = true;
            let run_cpu = !inner.has_active_gpu() && inner.cpu_fallback.is_some();
            (run_cpu, inner.texture.clone())
        };
        if run_cpu {
            run_cpu_fallback_unlocked(&self.inner);
        } else {
            // Bump version signal without allocating or rewriting pixels.
            texture.update(|_| {});
        }
    }

    /// Resize the viewport to `width × height` pixels.
    pub fn resize(&self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        let (texture, fb) = {
            let mut inner = self.inner.borrow_mut();
            if inner.size == (w, h) {
                return;
            }
            inner.size = (w, h);
            inner.gpu_target = None;
            inner.gpu_dirty = true;
            let fb = if !inner.has_active_gpu() {
                inner.cpu_fallback.take()
            } else {
                None
            };
            (inner.texture.clone(), fb)
        };
        let len = (w as usize) * (h as usize) * 4;
        let mut buf = vec![0u8; len];
        if let Some(mut fb_fn) = fb {
            fb_fn(&mut buf, (w, h));
            let mut inner = self.inner.borrow_mut();
            if inner.cpu_fallback.is_none() {
                inner.cpu_fallback = Some(fb_fn);
            }
        }
        let _ = texture.update_from(w, h, &buf);
    }
}

fn run_cpu_fallback_unlocked(vp: &Rc<RefCell<ViewportInner>>) {
    let (size, texture, fb) = {
        let mut inner = vp.borrow_mut();
        (inner.size, inner.texture.clone(), inner.cpu_fallback.take())
    };
    if let Some(mut fb_fn) = fb {
        texture.update(|bgra| fb_fn(bgra, size));
        let mut inner = vp.borrow_mut();
        if inner.cpu_fallback.is_none() {
            inner.cpu_fallback = Some(fb_fn);
        }
    }
}

/// Detach all live [`GpuViewport`]s on the current thread from GPU mode and
/// refresh their CPU fallback buffers (invoked on runtime GPU-to-CPU fallback).
pub fn notify_cpu_fallback() {
    let live: Vec<Rc<RefCell<ViewportInner>>> = VIEWPORTS.with(|map| {
        let mut map = map.borrow_mut();
        let mut out = Vec::new();
        map.retain(|_, weak| {
            if let Some(rc) = weak.upgrade() {
                out.push(rc);
                true
            } else {
                false
            }
        });
        out
    });
    for vp in live {
        {
            let mut inner = vp.borrow_mut();
            inner.active_gpu = None;
            inner.gpu_target = None;
        }
        run_cpu_fallback_unlocked(&vp);
    }
}

/// Resolve `bitmap_id` against the thread-local [`GpuViewport`] registry,
/// executing any queued custom `wgpu` pass directly on VRAM.
pub(crate) fn resolve_viewport(gpu: &Gpu, bitmap_id: u64) -> Option<CachedBitmap> {
    if gpu.has_failed() {
        return None;
    }
    let vp_rc = VIEWPORTS.with(|map| {
        let mut map = map.borrow_mut();
        let rc = map.get(&bitmap_id).and_then(Weak::upgrade);
        if rc.is_none() {
            map.remove(&bitmap_id);
        }
        rc
    })?;

    let (w, h, view, tex_key, painter) = {
        let mut inner = vp_rc.borrow_mut();
        let (w, h) = inner.size;
        let max_dim = gpu.max_texture_dimension_2d();
        if w == 0 || h == 0 || w > max_dim || h > max_dim {
            return None;
        }
        inner.active_gpu = Some((gpu.id(), gpu.failed_flag()));

        let needs_alloc = inner
            .gpu_target
            .as_ref()
            .is_none_or(|t| t.gpu_id != gpu.id() || t.size != (w, h));
        if needs_alloc {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lipos-wgpu viewport"),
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
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&Default::default());
            inner.gpu_target = Some(GpuTarget {
                gpu_id: gpu.id(),
                texture,
                view,
                tex_key: alloc_vp_key(),
                size: (w, h),
            });
            inner.gpu_dirty = true;
        }

        let target = inner.gpu_target.as_ref()?;
        let view = target.view.clone();
        let tex_key = target.tex_key;
        let painter = if inner.gpu_dirty {
            inner.gpu_dirty = false;
            inner.gpu_painter.take()
        } else {
            None
        };
        (w, h, view, tex_key, painter)
    };

    if let Some(mut painter_fn) = painter {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lipos-wgpu custom viewport"),
            });
        {
            let mut ctx = CustomPassCtx {
                device: &gpu.device,
                queue: &gpu.queue,
                encoder: &mut encoder,
                target_view: &view,
                format: wgpu::TextureFormat::Bgra8Unorm,
                size: (w, h),
            };
            painter_fn(&mut ctx);
        }
        gpu.queue.submit([encoder.finish()]);
        let mut inner = vp_rc.borrow_mut();
        if inner.gpu_painter.is_none() {
            inner.gpu_painter = Some(painter_fn);
        }
    }

    Some(CachedBitmap {
        view,
        tex_key,
        width: w,
        height: h,
    })
}
