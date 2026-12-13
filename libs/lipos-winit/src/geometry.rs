// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a window is and how big: [`WindowGeometry`] to save and restore it
//! (with [`Window::position`](crate::Window::position) and friends), its
//! minimised/maximised state, and its size across DPI changes.

use lipos::WindowState;
use winit::dpi::PhysicalSize;
use winit::window::Window;

/// A window's place, to restore it next time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowGeometry {
    /// The outer top-left corner in physical desktop pixels; `None` where the
    /// system does not tell apps (Wayland).
    pub position: Option<(i32, i32)>,
    /// The inner size in logical pixels.
    pub size: (u32, u32),
    /// Whether it is maximised.
    pub maximized: bool,
    /// The name of the monitor it is on, if known.
    pub monitor: Option<String>,
}

pub(crate) fn geometry(window: &Window) -> WindowGeometry {
    let size = window.inner_size().to_logical::<u32>(window.scale_factor());
    WindowGeometry {
        position: window.outer_position().ok().map(|p| (p.x, p.y)),
        size: (size.width, size.height),
        maximized: window.is_maximized(),
        monitor: window.current_monitor().and_then(|m| m.name()),
    }
}

pub(crate) fn state(window: &Window) -> WindowState {
    if window.is_minimized() == Some(true) {
        WindowState::Minimized
    } else if window.is_maximized() {
        WindowState::Maximized
    } else {
        WindowState::Restored
    }
}

/// The physical size that keeps a window of `size` at `old` scale the same
/// logical size at `new` scale.
pub(crate) fn scaled_size(size: PhysicalSize<u32>, old: f64, new: f64) -> PhysicalSize<u32> {
    let scale = |px: u32| ((f64::from(px) / old * new).round() as u32).max(1);
    PhysicalSize::new(scale(size.width), scale(size.height))
}

/// Centre `window` on the monitor it opened on, in winit's own physical
/// coordinates (mixing in OS metrics breaks under DPI virtualisation). No-op
/// where the monitor or size is unknown, or positioning is not allowed
/// (Wayland).
pub(crate) fn centre_on_monitor(window: &Window) {
    let Some(monitor) = window.current_monitor() else {
        return;
    };
    let (screen, origin, size) = (monitor.size(), monitor.position(), window.outer_size());
    if screen.width == 0 || size.width == 0 {
        return;
    }
    let x = origin.x + ((screen.width as i32 - size.width as i32) / 2).max(0);
    let y = origin.y + ((screen.height as i32 - size.height as i32) / 2).max(0);
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}

#[cfg(test)]
mod tests {
    use super::scaled_size;
    use winit::dpi::PhysicalSize;

    #[test]
    fn scale_change_resizes_buffer() {
        let size = PhysicalSize::new(800, 600);
        assert_eq!(scaled_size(size, 1.0, 2.0), PhysicalSize::new(1600, 1200));
        assert_eq!(scaled_size(size, 1.0, 1.25), PhysicalSize::new(1000, 750));
        assert_eq!(scaled_size(PhysicalSize::new(1000, 750), 1.25, 1.0), size);
    }
}
