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
//! - `renderer`      — ViRenderer trait, FramebufferRenderer
//! - `node`          — ViNode trait
//! - `node_widgets`  — typed Signal-driven widgets
//! - `app_runner`    — ViApp tick-based runner
//! - `surface`       — direct drawing helpers on a ViSurface
//! - `theme`         — ViTheme trait and built-in themes
//! - `prelude`       — common re-exports

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod animation;
pub mod app_runner;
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
pub mod surface_renderer;
pub mod theme;
pub mod window_lifecycle;

// ─── GPU renderer convenience re-exports ─────────────────────────────────────
pub use executor::{CommandExecutor, CpuExecutor};
pub use gpu_renderer::GpuRenderer;

// ─── ViUI v2 macros ───────────────────────────────────────────────────────────
//
// vi_design! proc macro: inline .vi DSL component declaration.
// Re-exported from viui-macros so callers need only depend on viui.
pub use viui_macros::vi_design;

/// Create a `Column` (vertical stack) from widget expressions.
///
/// ```rust,ignore
/// let ui = vstack!(label, button, label2);
/// ```
#[macro_export]
macro_rules! vstack {
    ($($child:expr),* $(,)?) => {
        $crate::node_widgets::column::Column::new(
            alloc::vec![
                $( alloc::boxed::Box::new($child)
                   as alloc::boxed::Box<dyn $crate::node::ViNode> ),*
            ]
        )
    };
}

/// Create a `Row` (horizontal stack) from widget expressions.
///
/// ```rust,ignore
/// let toolbar = hstack!(back_btn, title_label, menu_btn);
/// ```
#[macro_export]
macro_rules! hstack {
    ($($child:expr),* $(,)?) => {
        $crate::node_widgets::row::Row::new(
            alloc::vec![
                $( alloc::boxed::Box::new($child)
                   as alloc::boxed::Box<dyn $crate::node::ViNode> ),*
            ]
        )
    };
}
