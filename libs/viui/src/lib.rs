//! ViUI — Cellos native UI toolkit.
//!
//! `no_std` retained UI toolkit with direct pixel rendering. Widgets are
//! `ViNode`s driven by `Signal<T>` values; a changed signal marks only its
//! widget for repaint.
//!
//! ## Crate layout
//! - `layout`        — geometry (Size/Point/Rect), Length, Constraints, Padding
//! - `canvas`        — ViCanvas trait, FramebufferCanvas, Color, TextStyle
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
pub mod executor;
pub mod font_context;
#[cfg(feature = "gles2")]
pub mod gles2_canvas;
pub mod gpu_canvas;
pub mod gpu_cmd;
pub mod gpu_renderer;
pub mod input_bridge;
pub mod layout;
pub mod managed_surface;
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
pub mod value;
pub mod window_lifecycle;

// The Cellos `ViSurface` as a `PixelTarget`; moves to viui-cellos (standalone plan phase 03).
mod cellos_bridge;

// ─── GPU renderer convenience re-exports ─────────────────────────────────────
pub use executor::{CommandExecutor, CpuExecutor};
pub use gpu_renderer::GpuRenderer;

// ─── ViUI v2 macros ───────────────────────────────────────────────────────────
//
// vi_design! proc macro: inline .vi DSL component declaration.
// Re-exported from viui-macros so callers need only depend on viui.
pub use viui_macros::vi_design;

#[doc(hidden)]
pub mod __private {
    pub use alloc::vec;
}

/// A `Column` (vertical stack) of anything that is a widget.
///
/// ```rust,ignore
/// use viui::prelude::*;
/// let ui = viui::column![text("Count"), button("+").on_click(|| {})].spacing(8.0);
/// ```
#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => {
        $crate::node_widgets::column::Column::new($crate::__private::vec![
            $($crate::build::IntoNode::into_node($child)),*
        ])
    };
}

/// A `Row` (horizontal stack) of anything that is a widget.
///
/// ```rust,ignore
/// let toolbar = viui::row![button("Back"), text(title)];
/// ```
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => {
        $crate::node_widgets::row::Row::new($crate::__private::vec![
            $($crate::build::IntoNode::into_node($child)),*
        ])
    };
}
