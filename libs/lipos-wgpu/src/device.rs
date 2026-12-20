// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared `wgpu` device and adapter management for Lipos windows and headless
//! renderers.

use std::cell::RefCell;
use std::rc::Weak;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_GPU_ID: AtomicU64 = AtomicU64::new(1);

/// A `wgpu` instance, adapter, device and queue shared by renderers on one
/// thread, together with a runtime failure flag set on device loss or
/// uncaptured validation/OOM errors.
pub struct Gpu {
    /// Unique monotonic identifier for this logical GPU device.
    id: u64,
    /// The `wgpu` instance that created `adapter`.
    pub instance: wgpu::Instance,
    /// Selected hardware (or forced software) adapter.
    pub adapter: wgpu::Adapter,
    /// Logical GPU device.
    pub device: wgpu::Device,
    /// Command submission queue for `device`.
    pub queue: wgpu::Queue,
    /// Set by `wgpu` callbacks when the device is lost or hits an uncaptured
    /// error; callers switch to the CPU renderer when this becomes `true`.
    failed: Arc<AtomicBool>,
}

thread_local! {
    /// Per-thread weak reference to the shared GPU device.
    pub static SHARED: RefCell<Weak<Gpu>> = const { RefCell::new(Weak::new()) };
}

impl Gpu {
    /// Request an adapter compatible with `surface` (or any adapter for
    /// `None`) and build a device with resolution limits raised to the
    /// adapter's capabilities. Refuses software adapters unless `software` is
    /// `true`.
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
        let limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("lipos-wgpu"),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU device: {e}"))?;

        let failed = Arc::new(AtomicBool::new(false));
        let err_flag = Arc::clone(&failed);
        device.on_uncaptured_error(Arc::new(move |err| {
            err_flag.store(true, Ordering::Release);
            eprintln!("lipos-wgpu: uncaptured GPU error ({err}); flagging CPU fallback");
        }));
        let lost_flag = Arc::clone(&failed);
        device.set_device_lost_callback(move |reason, msg| {
            lost_flag.store(true, Ordering::Release);
            eprintln!("lipos-wgpu: GPU device lost ({reason:?}: {msg}); flagging CPU fallback");
        });

        Ok(Self {
            id: NEXT_GPU_ID.fetch_add(1, Ordering::Relaxed),
            instance,
            adapter,
            device,
            queue,
            failed,
        })
    }

    /// Unique monotonic identifier for this logical GPU device.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn failed_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.failed)
    }

    /// Create a headless GPU device (allowing software adapters such as
    /// lavapipe or WARP for tests and offline rendering).
    pub fn headless() -> Result<Self, String> {
        Self::new(Self::instance(), None, true)
    }

    /// Build a `wgpu::Instance` configured from the environment without a
    /// display handle.
    pub fn instance() -> wgpu::Instance {
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
    }

    /// Whether the device has reported a loss or uncaptured error.
    pub fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Manually mark this device as failed (used in tests or fatal errors).
    pub fn mark_failed(&self) {
        self.failed.store(true, Ordering::Release);
    }

    /// Maximum 2D texture dimension supported by this device.
    pub fn max_texture_dimension_2d(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// Clear the thread-local shared device so new windows will not attach to
    /// a lost device.
    pub fn clear_shared() {
        SHARED.with(|s| *s.borrow_mut() = Weak::new());
    }
}

/// A software adapter (llvmpipe, lavapipe, WARP) is refused unless `software`
/// is `true`.
pub fn check_software(adapter: &wgpu::Adapter, software: bool) -> Result<(), String> {
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu && !software {
        return Err(format!("only a software GPU ({})", info.name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Gpu;

    #[test]
    fn no_backend_reports_no_adapter() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::empty();
        let err = Gpu::new(wgpu::Instance::new(desc), None, true).err();
        assert!(err.is_some_and(|e| e.starts_with("no GPU adapter")));
    }
}
