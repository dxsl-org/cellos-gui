//! Common re-exports for ViUI consumers.
//!
//! Add `use viui::prelude::*` to import the most-used types without full paths.

pub use crate::canvas::{Color, FramebufferCanvas, TextStyle, ViCanvas};
pub use crate::event::{Event, KeyCode, Modifiers, MouseButton};
pub use crate::layout::{Axis, Constraints, Length, Padding, Point, Rect, Size};
pub use crate::node::ViNode;
pub use crate::signal::{Computed, Signal};
pub use crate::theme::{
    theme_for_palette, DarkTheme, KioskTheme, LightTheme, PaperTheme, RobotTheme, SystemPalette,
    ThemePreferenceState, ViTheme, DARK_THEME, LIGHT_THEME, PAPER_THEME,
};
