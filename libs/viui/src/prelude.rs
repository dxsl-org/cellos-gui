//! Common re-exports for ViUI consumers.
//!
//! Add `use viui::prelude::*` to import the builder (`text`, `button`, …) and
//! the types its closures name. The stacking macros are named explicitly,
//! `viui::column![..]` or `use viui::{column, row};`: a glob import of
//! `column` would be ambiguous with `core::column!`.

pub use crate::build::{
    button, canvas, card, checkbox, divider, dropdown, flex_column, flex_row, image, list,
    markdown, progress, rich_text, scroll, slider, space, text, text_edit, touch, IntoNode,
};
pub use crate::canvas::{Color, FramebufferCanvas, TextStyle, ViCanvas};
pub use crate::event::{Event, EventCx, KeyCode, Modifiers, MouseButton};
pub use crate::layout::{Axis, Constraints, Length, Padding, Point, Rect, Size};
pub use crate::node::ViNode;
pub use crate::node_widgets::text::TextSpan;
pub use crate::render_ctx::RenderCtx;
pub use crate::signal::{Computed, Signal};
pub use crate::theme::{
    theme_for_palette, DarkTheme, KioskTheme, LightTheme, PaperTheme, RobotTheme, SystemPalette,
    ThemePreferenceState, ViTheme, DARK_THEME, LIGHT_THEME, PAPER_THEME,
};
pub use crate::value::Value;
