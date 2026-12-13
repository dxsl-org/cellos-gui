// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which presenter shows a window: the CPU one (softbuffer) or, with the
//! `gpu` feature, one that uploads the damaged rows to a GPU texture.
//! Lipos draws on the CPU either way.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use lipos::render::{BufferTarget, SharedTarget};
use winit::window::Window;

use crate::present::{Present, SoftPresenter};
use crate::Error;

/// How a window's frames reach the screen. `LIPOS_BACKEND=cpu` or `=gpu`
/// in the environment overrides what the app asked for (`gpu` there also
/// accepts a software GPU, for tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Backend {
    /// The CPU presenter for now; the GPU one once it is the better
    /// default everywhere.
    #[default]
    Auto,
    /// Copy frames to the window through the CPU (softbuffer).
    Cpu,
    /// Upload damaged rows to a GPU texture and draw it (feature `gpu`).
    /// Without the feature, or without a hardware GPU (a software one such
    /// as llvmpipe or WARP is slower than the CPU presenter), the CPU
    /// presenter is used and the reason printed once.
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

/// The presenter for `window` drawing from `back`, and which one it is
/// (`Cpu` or `Gpu`). Errors: not even the CPU presenter could be made.
pub(crate) fn presenter(
    window: &Rc<Window>,
    back: &SharedTarget<BufferTarget>,
    requested: Backend,
) -> Result<(Box<dyn Present>, Backend), Error> {
    let env = std::env::var("LIPOS_BACKEND").ok();
    if let Some(software) = wants_gpu(requested, env.as_deref()) {
        match gpu(window, back, software) {
            Ok(presenter) => return Ok((presenter, Backend::Gpu)),
            Err(reason) => note_fallback(&reason),
        }
    }
    Ok((cpu(window, back)?, Backend::Cpu))
}

/// Size `presenter` for a `width` × `height` window, putting the CPU
/// presenter in its place (and `backend` to `Cpu`) when it cannot show that
/// size. `true` when the size changed (the app must repaint everything).
/// Errors: the CPU presenter could not be made.
pub(crate) fn resize(
    presenter: &mut Box<dyn Present>,
    backend: &mut Backend,
    (window, back): (&Rc<Window>, &SharedTarget<BufferTarget>),
    width: u32,
    height: u32,
) -> Result<bool, Error> {
    resize_with(presenter, backend, width, height, || cpu(window, back))
}

/// [`resize`] with the CPU presenter made by `cpu`.
fn resize_with(
    presenter: &mut Box<dyn Present>,
    backend: &mut Backend,
    width: u32,
    height: u32,
    cpu: impl FnOnce() -> Result<Box<dyn Present>, Error>,
) -> Result<bool, Error> {
    if !presenter.fits(width, height) {
        eprintln!("lipos-winit: a {width} x {height} window is too large for the GPU; presenting on the CPU");
        *presenter = cpu()?;
        *backend = Backend::Cpu;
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
fn gpu(
    window: &Rc<Window>,
    back: &SharedTarget<BufferTarget>,
    software: bool,
) -> Result<Box<dyn Present>, String> {
    let presenter = crate::present_gpu::GpuPresenter::new(window, back, software)?;
    Ok(Box::new(presenter))
}

#[cfg(not(feature = "gpu"))]
fn gpu(
    _: &Rc<Window>,
    _: &SharedTarget<BufferTarget>,
    _: bool,
) -> Result<Box<dyn Present>, String> {
    Err(String::from(
        "lipos-winit was built without the `gpu` feature",
    ))
}

/// Say once per process why windows fall back to the CPU presenter.
pub(crate) fn note_fallback(reason: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        eprintln!("lipos-winit: GPU presenter unavailable ({reason}); presenting on the CPU");
    }
}

#[cfg(test)]
mod tests {
    use super::{resize_with, wants_gpu, Backend, Present};

    /// A presenter showing windows up to `max` pixels wide and high.
    struct Fake {
        max: u32,
        size: (u32, u32),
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
    }

    #[test]
    fn a_window_too_large_for_the_gpu_moves_to_the_cpu() {
        let mut presenter: Box<dyn Present> = Box::new(Fake {
            max: 8192,
            size: (0, 0),
        });
        let mut backend = Backend::Gpu;
        let cpu = || -> Result<Box<dyn Present>, crate::Error> {
            Ok(Box::new(Fake {
                max: u32::MAX,
                size: (0, 0),
            }))
        };
        assert!(resize_with(&mut presenter, &mut backend, 3840, 2160, cpu).unwrap());
        assert_eq!(backend, Backend::Gpu, "fits: stays");
        assert!(resize_with(&mut presenter, &mut backend, 9000, 2160, cpu).unwrap());
        assert_eq!(backend, Backend::Cpu);
        assert!(
            presenter.fits(20_000, 20_000),
            "the CPU presenter took over"
        );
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
