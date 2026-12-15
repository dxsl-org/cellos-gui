// SPDX-License-Identifier: MIT OR Apache-2.0
//! Desktop platform adapter for Lipos: `App`s in winit windows. Lipos draws
//! on the CPU; frames reach the screen through softbuffer, or (feature
//! `gpu`, [`Backend::Gpu`]) as damaged rows uploaded to a GPU texture.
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
//! [`Host`] runs several windows on one loop, and its [`WindowOpener`] opens
//! more from UI code. Hosts that own their event loop (custom user events)
//! attach an app to each of their windows with [`Embedded`] instead.

#![deny(missing_docs)]

#[cfg(feature = "accesskit")]
mod access;
#[cfg(feature = "accesskit")]
mod access_convert;
mod backdrop;
mod backend;
#[cfg(feature = "dialogs")]
pub mod dialog;
mod embedded;
mod error;
mod files;
mod geometry;
mod host;
mod host_windows;
mod ime_gate;
mod input;
#[cfg(feature = "dialogs")]
mod message_dialog;
mod platform;
#[cfg(all(feature = "system-appearance", target_os = "linux"))]
mod portal;
#[cfg(all(feature = "system-appearance", target_os = "linux"))]
mod portal_appearance;
mod present;
#[cfg(feature = "gpu")]
mod present_gpu;
#[cfg(feature = "gpu")]
mod present_gpu_device;
#[cfg(feature = "gpu")]
mod present_gpu_pipeline;
#[cfg(feature = "gpu")]
mod present_gpu_texture;
mod services;
mod system_appearance;
#[cfg(feature = "system-appearance")]
mod system_fallback;
#[cfg(feature = "system-appearance")]
mod system_font;
mod window;
#[cfg(all(windows, feature = "backdrop"))]
mod windows_backdrop;
#[cfg(all(windows, feature = "win-chrome"))]
mod windows_chrome;
#[cfg(all(windows, feature = "win-chrome"))]
mod windows_frame;

pub use backend::Backend;
pub use embedded::Embedded;
pub use error::Error;
pub use geometry::WindowGeometry;
pub use host::{opener, Host, HostWindow, WindowHandle, WindowOpener};
#[cfg(feature = "system-appearance")]
pub use system_font::system_fonts;
pub use window::Window;

use lipos::render::Renderer;
use lipos::App;
use lipos::IntoNode;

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
