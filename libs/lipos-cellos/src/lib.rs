// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cellos platform adapter for Lipos.
//!
//! Everything that talks to the Cellos OS lives here, so `lipos` itself has no
//! Cellos dependency:
//! - [`Surface`]: a compositor surface as a `lipos::render::PixelTarget`;
//! - [`window_lifecycle`]: resize/minimize/close handling for app windows;
//! - [`managed_surface`]: one `App` driven on one compositor surface;
//! - [`mime_registry`]: desktop MIME-to-application association registry;
//! - [`input`]: input-service frames as `lipos::event::Event`s;
//! - [`appearance`]: the compositor's palette fed into `lipos::theme`;
//! - [`design`]: Cellos's look (Lipos's own design) for every app;
//! - [`chrome`]: Cellos app chrome (toolbars, sidebars, list/grid views);
//! - [`ShellTheme`]: shell colours (tabs, taskbar, Spotlight, reader mode);
//! - [`ThemePreferenceState`]: the desktop's palette preference.

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;

pub mod appearance;
pub mod chrome;
pub mod design;
pub mod icons;
pub mod input;
pub mod managed_surface;
pub mod mime_registry;
pub mod shell_theme;
mod surface;
mod theme_preference;
pub mod window_lifecycle;

pub use icons::icon_for_mime;
pub use mime_registry::{
    AppCandidate, AssociationRegistry, APP_CHROME, APP_FILES, APP_OCEL, APP_TERMINAL,
};
pub use shell_theme::{shell_theme, ShellTheme};
pub use surface::Surface;
pub use theme_preference::ThemePreferenceState;
