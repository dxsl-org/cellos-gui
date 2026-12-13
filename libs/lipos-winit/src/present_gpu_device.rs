// SPDX-License-Identifier: MIT OR Apache-2.0
//! The GPU presenter's device, shared by every window of the thread, and
//! the window surfaces made from its instance.

use std::cell::RefCell;
use std::rc::Weak;

use winit::window::Window;

/// The device every window of this thread presents with.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

thread_local! {
    pub static SHARED: RefCell<Weak<Gpu>> = const { RefCell::new(Weak::new()) };
}

impl Gpu {
    /// A device that can draw to `surface` (made from `instance`) — or to
    /// anything, for `None`. Errors: no adapter or device, or only a
    /// software adapter and `software` is false (checked before a device
    /// is made).
    pub fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        software: bool,
    ) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU adapter: {e}"))?;
        check_software(&adapter, software)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("lipos-winit present"),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU device: {e}"))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    pub fn instance() -> wgpu::Instance {
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
    }
}

/// A software adapter (llvmpipe, WARP) presents slower than the CPU
/// presenter: refused unless `software`.
pub fn check_software(adapter: &wgpu::Adapter, software: bool) -> Result<(), String> {
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu && !software {
        return Err(format!("only a software GPU ({})", info.name));
    }
    Ok(())
}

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

#[cfg(test)]
mod tests {
    use super::Gpu;

    #[test]
    fn backend_gpu_falls_back_to_cpu_without_adapter() {
        // No backend at all: as on a machine without a usable GPU.
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::empty();
        let err = Gpu::new(wgpu::Instance::new(desc), None, true).err();
        assert!(err.is_some_and(|e| e.starts_with("no GPU adapter")));
    }
}
