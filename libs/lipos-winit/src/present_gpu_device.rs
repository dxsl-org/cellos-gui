// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared `wgpu` device re-exported from `lipos-wgpu` plus window surface
//! creation (which remains here because `create_surface_unsafe` requires
//! `unsafe`).

pub use lipos_wgpu::{check_software, Gpu, SHARED};
use winit::window::Window;

/// A surface for `window`. The caller keeps `window` alive for as long as
/// the surface (`GpuPresenter`'s field order).
pub fn make_surface(
    instance: &wgpu::Instance,
    window: &Window,
) -> Result<wgpu::Surface<'static>, String> {
    // SAFETY: the window and its display outlive the surface: the caller
    // holds the window past it, and the display lives as long as the loop.
    unsafe {
        let target = wgpu::SurfaceTargetUnsafe::from_display_and_window(window, window)
            .map_err(|e| format!("window handle: {e}"))?;
        instance.create_surface_unsafe(target)
    }
    .map_err(|e| format!("GPU surface: {e}"))
}
