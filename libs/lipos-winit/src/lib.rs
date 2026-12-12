// SPDX-License-Identifier: MIT OR Apache-2.0
//! Desktop platform adapter for Lipos: one `App` in one winit window,
//! presented with softbuffer (CPU frames, no GPU).
//!
//! ```no_run
//! use lipos::prelude::*;
//!
//! lipos_winit::run("Hello", (480, 320), || Text::new("Hello from Lipos")).unwrap();
//! ```
//!
//! [`Window`] sets a minimum size, centring and the like; UI code closes the
//! window through `App::close_handle`.
//!
//! Lengths are logical pixels: the app is drawn at the window's DPI scale
//! (`App::set_scale`), and again when it changes (the window moves to another
//! monitor).
//!
//! Hosts that own their event loop (several windows, custom user events)
//! attach an app to each of their windows with [`Embedded`] instead.

#![deny(missing_docs)]

mod app;
mod embedded;
mod error;
mod input;
mod platform;
#[cfg(all(feature = "system-appearance", target_os = "linux"))]
mod portal;
#[cfg(all(feature = "system-appearance", target_os = "linux"))]
mod portal_appearance;
mod present;
mod system_appearance;
#[cfg(feature = "system-appearance")]
mod system_font;
mod window;

pub use embedded::Embedded;
pub use error::Error;
#[cfg(feature = "system-appearance")]
pub use system_font::system_fonts;
pub use window::Window;

use lipos::render::Renderer;
use lipos::App;
use lipos::IntoNode;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::WindowAttributes;

/// Default text size in logical pixels.
const TEXT_PX: f32 = 16.0;

/// Open a `title` window of `size` logical pixels showing the tree `root`
/// builds, and run until the window is closed: [`Window::run`] with default
/// options.
pub fn run<F, N>(title: &str, size: (u32, u32), root: F) -> Result<(), Error>
where
    F: FnOnce() -> N + 'static,
    N: IntoNode,
{
    Window::new(title, size).run(root)
}

/// Like [`run`], but `make` builds the `App` itself from the window's
/// renderer: [`Window::run_app`] with default options. The Cellos adapter
/// takes the same maker.
pub fn run_app<F>(title: &str, size: (u32, u32), make: F) -> Result<(), Error>
where
    F: FnOnce(Box<dyn Renderer>) -> App + 'static,
{
    Window::new(title, size).run_app(make)
}

fn start(
    attributes: WindowAttributes,
    centered: bool,
    make: Box<app::MakeApp>,
) -> Result<(), Error> {
    let event_loop = EventLoop::new().map_err(|e| Error::EventLoop(e.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut app = app::Handler::new(attributes, centered, make, proxy);
    event_loop
        .run_app(&mut app)
        .map_err(|e| Error::EventLoop(e.to_string()))?;
    app.error.map_or(Ok(()), Err)
}
