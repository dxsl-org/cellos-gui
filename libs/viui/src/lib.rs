//! ViUI — a `no_std` retained UI toolkit; platforms plug in through
//! [`target::PixelTarget`] (Cellos: the `viui-cellos` crate).
//!
//! `no_std` retained UI toolkit with direct pixel rendering. Widgets are
//! `ViNode`s driven by `Signal<T>` values; a changed signal marks only its
//! widget for repaint.
//!
//! ## Crate layout
//! - `layout`        — geometry (Size/Point/Rect), Length, Constraints, Padding
//! - `canvas`        — ViCanvas trait, FramebufferCanvas, Color, Font
//! - `event`         — input Event enum
//! - `signal`        — Signal<T>, Computed<T>, SubscriptionHandle
//! - `dirty`         — DirtyRect partial-repaint accumulator
//! - `renderer`      — ViRenderer trait, TargetRenderer
//! - `target`        — PixelTarget (the platform pixel buffer), BufferTarget
//! - `node`          — ViNode trait
//! - `node_widgets`  — typed Signal-driven widgets
//! - `app_runner`    — ViApp tick-based runner
//! - `surface`       — direct drawing helpers on a PixelTarget
//! - `theme`         — ViTheme trait and built-in themes
//! - `prelude`       — common re-exports

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
// `.vi` output names the crate `viui::`; vi_eject_tests compiles it in-crate.
#[cfg(test)]
extern crate self as viui;

pub mod animation;
pub mod app_runner;
pub mod build;
pub mod canvas;
pub mod dirty;
pub mod event;
pub mod font_context;
pub mod layout;
mod layout_cx;
/// Page navigation (router, stack, tabs). Unstable: not part of the API until
/// it is driven by a `Signal` route.
#[doc(hidden)]
pub mod navigation;
pub mod node;
pub mod node_widgets;
pub mod overlay;
pub mod prelude;
pub mod render_ctx;
pub mod renderer;
pub mod signal;
pub mod surface;
pub mod target;
pub mod theme;
mod tree;
pub mod value;

// ─── ViUI v2 macros ───────────────────────────────────────────────────────────
//
// vi_design! proc macro: inline .vi DSL component declaration.
// Re-exported from viui-macros so callers need only depend on viui.
pub use viui_macros::vi_design;

#[doc(hidden)]
pub mod __private {
    pub use alloc::vec;
}

/// A column of anything that is a widget: a [`FlexBox`](crate::node_widgets::FlexBox)
/// that hugs its content (`build::column_of`), 4 px gap by default.
///
/// ```rust,ignore
/// use viui::prelude::*;
/// let ui = viui::column![text("Count"), button("+").on_click(|| {})].gap(8.0);
/// ```
#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => {
        $crate::build::column_of($crate::__private::vec![
            $($crate::build::IntoNode::into_node($child)),*
        ])
    };
}

/// A row of anything that is a widget: a [`FlexBox`](crate::node_widgets::FlexBox)
/// that hugs its content (`build::row_of`), 4 px gap by default.
///
/// ```rust,ignore
/// let toolbar = viui::row![button("Back"), text(title)];
/// ```
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => {
        $crate::build::row_of($crate::__private::vec![
            $($crate::build::IntoNode::into_node($child)),*
        ])
    };
}
