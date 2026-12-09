// SPDX-License-Identifier: MIT
//! Cellos platform adapter for viUI.
//!
//! Everything that talks to the Cellos OS lives here, so `viui` itself has no
//! Cellos dependency:
//! - [`Surface`]: a compositor surface as a `viui::target::PixelTarget`;
//! - [`window_lifecycle`]: resize/minimize/close handling for app windows;
//! - [`managed_surface`]: one `ViApp` driven on one compositor surface;
//! - [`input`]: input-service frames as `viui::event::Event`s;
//! - [`appearance`]: the compositor's palette fed into `viui::theme`.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod appearance;
pub mod icons;
pub mod input;
pub mod managed_surface;
mod surface;
pub mod window_lifecycle;

pub use icons::icon_for_mime;
pub use surface::Surface;
