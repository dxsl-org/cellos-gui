// SPDX-License-Identifier: MIT
//! Desktop platform adapter for viUI: one `ViApp` in one winit window,
//! presented with softbuffer (CPU frames, no GPU).
//!
//! ```no_run
//! use viui::prelude::*;
//!
//! viui_winit::run("Hello", (480, 320), || text("Hello from viUI").into_node()).unwrap();
//! ```
//!
//! Layout is in physical pixels; only the default font size follows the
//! window's DPI scale.

mod app;
pub mod events;
pub mod present;

use viui::node::ViNode;
use winit::dpi::LogicalSize;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::Window;

/// Open a `title` window of `size` logical pixels showing the tree `root`
/// builds, and run until the window is closed.
///
/// `root` runs once the window exists (winit's `resumed`). Errors: the event
/// loop could not start, or the window/softbuffer surface could not be made or
/// presented to.
pub fn run<F>(title: &str, size: (u32, u32), root: F) -> Result<(), String>
where
    F: FnOnce() -> Box<dyn ViNode>,
{
    let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let attributes = Window::default_attributes()
        .with_title(title)
        .with_inner_size(LogicalSize::new(size.0, size.1));
    let mut app = app::App::new(attributes, root);
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("event loop: {e}"))?;
    app.error.map_or(Ok(()), Err)
}
