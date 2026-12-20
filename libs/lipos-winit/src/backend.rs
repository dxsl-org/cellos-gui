// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which backend renders and shows a window: the CPU one (softbuffer +
//! `TargetRenderer`) or, with the `gpu` feature, `lipos-wgpu` (`GpuRenderer`
//! + `GpuPresenter`).

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use lipos::render::{BufferTarget, Renderer, SharedTarget, TargetRenderer};
use winit::window::Window;

use crate::present::{Present, SoftPresenter};
use crate::Error;

/// How a window is rendered and presented. `LIPOS_BACKEND=cpu` or `=gpu`
/// in the environment overrides what the app asked for (`gpu` there also
/// accepts a software GPU, for tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Backend {
    /// The CPU backend for now; the GPU one once it is the better default
    /// everywhere.
    #[default]
    Auto,
    /// Render on the CPU and copy frames through softbuffer.
    Cpu,
    /// Render and present on the GPU through `wgpu` (feature `gpu`).
    /// Without the feature, or without a hardware GPU (a software one such
    /// as llvmpipe or WARP is slower than the CPU path), the CPU backend is
    /// used and the reason printed once.
    Gpu,
}

/// For `requested` and `LIPOS_BACKEND`'s value: `None` for the CPU, else
/// `Some(software)`: try the GPU, accepting a software one or not.
fn wants_gpu(requested: Backend, env: Option<&str>) -> Option<bool> {
    match env.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("gpu") => Some(true),
        Some(v) if v.eq_ignore_ascii_case("cpu") => None,
        _ => (requested == Backend::Gpu).then_some(false),
    }
}

type RenderPair = (Box<dyn Renderer>, Box<dyn Present>);
type BackendInit = (Box<dyn Renderer>, Box<dyn Present>, Backend);

/// Build the `(Renderer, Present, Backend)` pair for `window`.
pub(crate) fn renderer_and_presenter(
    window: &Rc<Window>,
    back: &SharedTarget<BufferTarget>,
    requested: Backend,
) -> Result<BackendInit, Error> {
    let env = std::env::var("LIPOS_BACKEND").ok();
    if let Some(software) = wants_gpu(requested, env.as_deref()) {
        match gpu(window, software) {
            Ok((renderer, presenter)) => return Ok((renderer, presenter, Backend::Gpu)),
            Err(reason) => note_fallback(&reason),
        }
    }
    let presenter = cpu(window, back)?;
    let renderer: Box<dyn Renderer> = Box::new(TargetRenderer::from_shared(back.clone()));
    Ok((renderer, presenter, Backend::Cpu))
}

/// Size `presenter` for a `width` × `height` window, switching both the
/// presenter and `app`'s renderer to CPU when the GPU cannot fit that size.
/// Returns `true` when the size changed (or backend switched).
pub(crate) fn resize(
    presenter: &mut Box<dyn Present>,
    backend: &mut Backend,
    app: Option<&mut lipos::App>,
    (window, back): (&Rc<Window>, &SharedTarget<BufferTarget>),
    width: u32,
    height: u32,
) -> Result<bool, Error> {
    resize_with(
        presenter,
        backend,
        width,
        height,
        || cpu(window, back),
        || {
            #[cfg(feature = "gpu")]
            lipos_wgpu::viewport::notify_cpu_fallback();
            if let Some(app) = app {
                app.set_renderer(Box::new(TargetRenderer::from_shared(back.clone())));
            }
        },
    )
}

/// Switch an active GPU window to the CPU renderer and presenter at runtime
/// (e.g. after device loss or an uncaptured GPU validation/OOM error).
pub(crate) fn fallback_to_cpu(
    presenter: &mut Box<dyn Present>,
    backend: &mut Backend,
    app: &mut lipos::App,
    (window, back): (&Rc<Window>, &SharedTarget<BufferTarget>),
    (width, height): (u32, u32),
    reason: &str,
) -> Result<(), Error> {
    #[cfg(feature = "gpu")]
    {
        lipos_wgpu::Gpu::clear_shared();
        lipos_wgpu::viewport::notify_cpu_fallback();
    }
    note_fallback(reason);
    let mut soft = cpu(window, back)?;
    soft.resize(width, height);
    *presenter = soft;
    *backend = Backend::Cpu;
    app.set_renderer(Box::new(TargetRenderer::from_shared(back.clone())));
    Ok(())
}

/// [`resize`] with injectable CPU presenter and renderer switch hooks.
fn resize_with(
    presenter: &mut Box<dyn Present>,
    backend: &mut Backend,
    width: u32,
    height: u32,
    cpu: impl FnOnce() -> Result<Box<dyn Present>, Error>,
    swap_renderer: impl FnOnce(),
) -> Result<bool, Error> {
    if !presenter.fits(width, height) {
        eprintln!(
            "lipos-winit: a {width} x {height} window is too large for the GPU; switching to the CPU"
        );
        *presenter = cpu()?;
        *backend = Backend::Cpu;
        swap_renderer();
        presenter.resize(width, height);
        return Ok(true);
    }
    Ok(presenter.resize(width, height))
}

/// The CPU presenter. Errors: softbuffer could not attach to `window`.
pub(crate) fn cpu(
    window: &Rc<Window>,
    back: &SharedTarget<BufferTarget>,
) -> Result<Box<dyn Present>, Error> {
    let soft = SoftPresenter::new(window.clone(), back.clone())
        .map_err(|e| Error::Surface(e.to_string()))?;
    Ok(Box::new(soft))
}

#[cfg(feature = "gpu")]
struct SharedGpuRenderer(Rc<std::cell::RefCell<lipos_wgpu::GpuRenderer>>);

#[cfg(feature = "gpu")]
impl Renderer for SharedGpuRenderer {
    fn render(
        &mut self,
        damage: Option<lipos::layout::Rect>,
        draw: &mut dyn FnMut(&mut dyn lipos::render::Canvas),
    ) {
        self.0.borrow_mut().render(damage, draw);
    }

    fn size(&self) -> (u32, u32) {
        self.0.borrow().size()
    }
}

#[cfg(feature = "gpu")]
fn gpu(window: &Rc<Window>, software: bool) -> Result<RenderPair, String> {
    let (renderer, presenter) = crate::present_gpu::GpuPresenter::new(window, software)?;
    Ok((Box::new(SharedGpuRenderer(renderer)), Box::new(presenter)))
}

#[cfg(not(feature = "gpu"))]
fn gpu(_: &Rc<Window>, _: bool) -> Result<RenderPair, String> {
    Err(String::from(
        "lipos-winit was built without the `gpu` feature",
    ))
}

/// Say once per process why windows fall back to the CPU backend.
pub(crate) fn note_fallback(reason: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        eprintln!("lipos-winit: GPU backend unavailable ({reason}); running on the CPU");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{resize_with, wants_gpu, Backend, Present};

    /// A presenter showing windows up to `max` pixels wide and high.
    struct Fake {
        max: u32,
        size: (u32, u32),
        failed: bool,
    }

    impl Present for Fake {
        fn resize(&mut self, width: u32, height: u32) -> bool {
            let changed = self.size != (width, height);
            self.size = (width, height);
            changed
        }
        fn present(&mut self) -> Result<bool, String> {
            Ok(false)
        }
        fn present_all(&mut self) -> Result<bool, String> {
            Ok(false)
        }
        fn fits(&self, width: u32, height: u32) -> bool {
            width <= self.max && height <= self.max
        }
        fn device_failed(&self) -> bool {
            self.failed
        }
    }

    #[test]
    fn a_window_too_large_for_the_gpu_moves_to_the_cpu() {
        let mut presenter: Box<dyn Present> = Box::new(Fake {
            max: 8192,
            size: (0, 0),
            failed: false,
        });
        let mut backend = Backend::Gpu;
        let swapped = Cell::new(false);
        let cpu = || -> Result<Box<dyn Present>, crate::Error> {
            Ok(Box::new(Fake {
                max: u32::MAX,
                size: (0, 0),
                failed: false,
            }))
        };
        assert!(
            resize_with(&mut presenter, &mut backend, 3840, 2160, cpu, || swapped
                .set(true))
            .unwrap()
        );
        assert_eq!(backend, Backend::Gpu, "fits: stays");
        assert!(!swapped.get());
        assert!(
            resize_with(&mut presenter, &mut backend, 9000, 2160, cpu, || swapped
                .set(true))
            .unwrap()
        );
        assert_eq!(backend, Backend::Cpu);
        assert!(swapped.get(), "renderer was swapped alongside presenter");
        assert!(
            presenter.fits(20_000, 20_000),
            "the CPU presenter took over"
        );
    }

    #[test]
    fn device_failed_flag_reports_runtime_gpu_loss() {
        let presenter: Box<dyn Present> = Box::new(Fake {
            max: 8192,
            size: (640, 480),
            failed: true,
        });
        assert!(presenter.device_failed());
    }

    #[test]
    fn the_environment_overrides_the_apps_choice() {
        assert_eq!(
            wants_gpu(Backend::Auto, None),
            None,
            "Auto stays on the CPU"
        );
        assert_eq!(wants_gpu(Backend::Gpu, None), Some(false), "hardware only");
        assert_eq!(wants_gpu(Backend::Cpu, None), None);
        assert_eq!(
            wants_gpu(Backend::Cpu, Some(" GPU ")),
            Some(true),
            "any GPU, forced"
        );
        assert_eq!(wants_gpu(Backend::Gpu, Some("cpu")), None);
        assert_eq!(
            wants_gpu(Backend::Gpu, Some("x")),
            Some(false),
            "unknown values are ignored"
        );
    }
}
