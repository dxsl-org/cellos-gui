// SPDX-License-Identifier: MIT OR Apache-2.0
//! What an app needs: `use lipos::prelude::*` imports the builder (`text`,
//! `button`, …), the types its closures name and the app runner. A widget
//! author adds [`widget`].
//!
//! The stacking macros are named explicitly, `lipos::column![..]` or
//! `use lipos::{column, row};`: a glob import of `column` would be ambiguous
//! with `core::column!`.

pub use crate::build::{
    button, card, checkbox, divider, drawing, dropdown, flex_column, flex_row, image, list,
    markdown, progress, rich_text, scroll, slider, space, text, text_edit, touch, IntoNode,
};
pub use crate::event::{Event, KeyCode, Modifiers, MouseButton};
pub use crate::layout::Length;
pub use crate::render::Color;
pub use crate::signal::{Computed, Signal};
pub use crate::theme::{
    DarkTheme, KioskTheme, LightTheme, PaperTheme, RobotTheme, SystemPalette, Theme, DARK_THEME,
    LIGHT_THEME, PAPER_THEME,
};
pub use crate::value::Value;
pub use crate::widgets::TextSpan;
pub use crate::App;

/// Everything in the prelude, plus what implementing [`Node`](crate::Node)
/// takes: `use lipos::prelude::widget::*`.
pub mod widget {
    pub use super::*;
    pub use crate::layout::{Axis, Constraints, LayoutCx, Padding, Point, Rect, Size};
    pub use crate::node::RenderCtx;
    pub use crate::node::{event_children, paint_children, DirtyRegion, EventCx, Measure, Node};
    pub use crate::render::{Canvas, Font, FramebufferCanvas};
    pub use crate::signal::SubscriptionHandle;
}
