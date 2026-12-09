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
//! Layout is in physical pixels. [`run`] sets the default font size from the
//! window's DPI scale when the window opens; a later scale change keeps it.

mod app;
pub mod events;
pub mod present;

use viui::app_runner::ViApp;
use viui::node::ViNode;
use viui::renderer::ViRenderer;
use winit::dpi::LogicalSize;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::Window;

/// Default text size in logical pixels.
const TEXT_PX: f32 = 16.0;

/// Open a `title` window of `size` logical pixels showing the tree `root`
/// builds, and run until the window is closed.
///
/// `root` runs once the window exists (winit's `resumed`). Errors: the event
/// loop could not start, or the window/softbuffer surface could not be made or
/// presented to.
pub fn run<F>(title: &str, size: (u32, u32), root: F) -> Result<(), String>
where
    F: FnOnce() -> Box<dyn ViNode> + 'static,
{
    run_app(title, size, move |renderer, scale| {
        ViApp::new(root(), renderer).with_font(viui_fonts::INTER_REGULAR, TEXT_PX * scale)
    })
}

/// Like [`run`], but `make` builds the `ViApp` itself from the window's
/// renderer and DPI scale, for apps that need it: an action queue shared with
/// a `dropdown` (`ViApp::with_action_queue`), animations, toasts, a theme or
/// font of their own.
pub fn run_app<F>(title: &str, size: (u32, u32), make: F) -> Result<(), String>
where
    F: FnOnce(Box<dyn ViRenderer>, f32) -> ViApp + 'static,
{
    let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let attributes = Window::default_attributes()
        .with_title(title)
        .with_inner_size(LogicalSize::new(size.0, size.1));
    let mut app = app::App::new(attributes, Box::new(make));
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("event loop: {e}"))?;
    app.error.map_or(Ok(()), Err)
}
