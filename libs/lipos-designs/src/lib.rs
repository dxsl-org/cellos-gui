// SPDX-License-Identifier: MIT OR Apache-2.0
//! Design systems for [Lipos](https://github.com/dxsl-org/lipos): each is a
//! [`Design`](lipos::theme::Design) with a light and a dark theme sharing its
//! own [`Look`](lipos::theme::Look). Pick one for an app:
//!
//! ```no_run
//! # fn app(app: &mut lipos::App) {
//! app.set_design(&lipos_designs::FLUENT);
//! # }
//! ```
//!
//! or let [`native_design`] pick the one for the OS (feature `native`). The
//! app keeps following the system palette, accent and contrast.
//!
//! | Feature | Design | Look |
//! |---|---|---|
//! | `fluent` | [`FLUENT`] | Windows 11 inspired: 4 px corners, accent-filled marks, layered fills |
//! | `material` | [`MATERIAL`] | Material 3: pill buttons, tonal surfaces, state layers |
//! | `cupertino` | [`CUPERTINO`] | macOS inspired: compact, soft depth, blue focus glow |
//! | `lipos` | [`LIPOS`] | Lipos's own (Cellos): dark-first, quiet borders, tight spacing |
//! | `classic` | [`CLASSIC`] | Classic desktop: grey 3D bevels, square corners |
//!
//! No platform fonts, icons or images are bundled: the designs are drawn.
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

#[allow(dead_code)] // each design uses part of it
mod skin;
pub use skin::Themed;

#[cfg(feature = "classic")]
mod classic;
#[cfg(feature = "classic")]
pub use classic::{Classic, ClassicLook, CLASSIC, CLASSIC_DARK, CLASSIC_LIGHT};

#[cfg(feature = "cupertino")]
mod cupertino;
#[cfg(feature = "cupertino")]
pub use cupertino::{Cupertino, CupertinoLook, CUPERTINO, CUPERTINO_DARK, CUPERTINO_LIGHT};

#[cfg(feature = "fluent")]
mod fluent;
#[cfg(feature = "fluent")]
pub use fluent::{Fluent, FluentLook, FLUENT, FLUENT_DARK, FLUENT_LIGHT};

#[cfg(feature = "lipos")]
mod lipos_design;
#[cfg(feature = "lipos")]
pub use lipos_design::{Lipos, LiposLook, LIPOS, LIPOS_DARK, LIPOS_LIGHT};

#[cfg(feature = "material")]
mod material;
#[cfg(feature = "material")]
pub use material::{Material, MaterialLook, MATERIAL, MATERIAL_DARK, MATERIAL_LIGHT};

/// The design for the OS this app is built for: Fluent on Windows, Cupertino
/// on macOS and iOS, Lipos elsewhere (Linux desktops, Cellos).
#[cfg(feature = "native")]
pub fn native_design() -> &'static dyn lipos::theme::Design {
    if cfg!(windows) {
        &FLUENT
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        &CUPERTINO
    } else {
        &LIPOS
    }
}
