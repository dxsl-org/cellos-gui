// SPDX-License-Identifier: MIT
//! Lipos — a `no_std` retained UI toolkit. Widgets are [`Node`]s driven by
//! [`Signal`]s; a changed signal repaints only the widgets that read it.
//! Platforms plug in through a [`PixelTarget`] (`lipos-winit` on the desktop,
//! `lipos-cellos` on Cellos).
//!
//! ```rust,ignore
//! use lipos::prelude::*;
//!
//! let count = Signal::new(0);
//! let c = count.clone();
//! let ui = lipos::column![
//!     text(count.map(|n| alloc::format!("Count: {n}"))),
//!     button("+1").on_click(move || c.update(|n| *n += 1)),
//! ];
//! ```
//!
//! ## Modules
//! - [`build`] — one function per widget, and [`column!`]/[`row!`]
//! - [`widgets`] — the widget types
//! - [`node`] — the [`Node`] trait and the contexts it is called with
//! - [`render`] — the [`render::Canvas`] trait, renderers and pixel targets
//! - [`layout`], [`event`], [`theme`], [`animation`], [`signal`]
//! - [`surface`] — immediate drawing on a [`PixelTarget`], outside any tree
//! - [`prelude`] — what an app needs; [`prelude::widget`] adds what a widget
//!   author needs

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;
// `.lps` output names the crate `lipos::`; lps_eject_tests compiles it in-crate.
#[cfg(test)]
extern crate self as lipos;

pub mod animation;
mod app_runner;
pub mod build;
mod canvas;
mod dirty;
pub mod event;
mod font_context;
pub mod layout;
mod layout_cx;
/// Page navigation (router, stack, tabs). Unstable: not part of the API until
/// it is driven by a `Signal` route.
#[doc(hidden)]
pub mod navigation;
pub mod node;
mod overlay;
pub mod prelude;
mod render_ctx;
mod renderer;
pub mod signal;
pub mod surface;
mod target;
pub mod theme;
mod tree;
mod value;
pub mod widgets;

/// Drawing: the canvas trait widgets paint through, the renderers that drive
/// a frame, and the pixel targets they draw into.
pub mod render {
    pub use crate::canvas::{Canvas, Color, Font, FramebufferCanvas};
    pub use crate::font_context::FontContext;
    pub use crate::renderer::{Renderer, SharedTarget, TargetRenderer};
    pub use crate::target::{BufferTarget, PixelFormat, PixelRect, PixelTarget};
}

pub use app_runner::App;
pub use build::IntoNode;
pub use node::Node;
pub use renderer::TargetRenderer;
pub use signal::{Computed, Signal};
pub use target::{BufferTarget, PixelTarget};
pub use theme::Theme;
pub use value::Value;

/// Declare components inline in the `.lps` DSL; they compile to the same
/// builder code `lipos-build` writes for `.lps` files.
#[cfg(feature = "macros")]
pub use lipos_macros::lps;

#[doc(hidden)]
pub mod __private {
    pub use alloc::vec;
}

/// A column of anything that is a widget: a [`FlexBox`](crate::widgets::FlexBox)
/// that hugs its content (`build::column_of`), 4 px gap by default.
///
/// ```rust,ignore
/// use lipos::prelude::*;
/// let ui = lipos::column![text("Count"), button("+").on_click(|| {})].gap(8.0);
/// ```
#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => {
        $crate::build::column_of($crate::__private::vec![
            $($crate::build::IntoNode::into_node($child)),*
        ])
    };
}

/// A row of anything that is a widget: a [`FlexBox`](crate::widgets::FlexBox)
/// that hugs its content (`build::row_of`), 4 px gap by default.
///
/// ```rust,ignore
/// let toolbar = lipos::row![button("Back"), text(title)];
/// ```
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => {
        $crate::build::row_of($crate::__private::vec![
            $($crate::build::IntoNode::into_node($child)),*
        ])
    };
}
