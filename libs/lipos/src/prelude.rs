// SPDX-License-Identifier: MIT OR Apache-2.0
//! What an app needs: `use lipos::prelude::*` imports every widget type, the
//! types its closures name and the app runner. A widget author adds [`widget`].
//!
//! The stacking macros are named explicitly, `lipos::column![..]` or
//! `use lipos::{column, row};`: a glob import of `column` would be ambiguous
//! with `core::column!`.

pub use crate::date::{Date, DateLabels, Time};
pub use crate::event::{Event, KeyCode, Modifiers, MouseButton};
pub use crate::layout::Length;
pub use crate::model::{Model, ModelEvent, ModelNotify, ModelRc, VecModel};
pub use crate::node::IntoNode;
pub use crate::platform::CursorIcon;
pub use crate::popup::{Placement, PopupHandle};
pub use crate::render::{Bitmap, Color, Paint, Texture};
pub use crate::signal::{Computed, Signal};
pub use crate::text::{
    FontFamily, FontWeight, HorizontalAlignment, TextDirection, TextOverflow, TextStyle, TextWrap,
    VerticalAlignment,
};
pub use crate::theme::{
    DarkTheme, KioskTheme, LightTheme, PaperTheme, RobotTheme, SystemPalette, Theme, DARK_THEME,
    LIGHT_THEME, PAPER_THEME,
};
pub use crate::value::Value;
pub use crate::widgets::*;
pub use crate::{App, Callback, CloseHandle, FocusHandle, TreeSlot};

/// Everything in the prelude, plus what implementing [`Node`](crate::Node)
/// takes: `use lipos::prelude::widget::*`.
pub mod widget {
    pub use super::*;
    pub use crate::layout::{Axis, Constraints, LayoutCx, Padding, Point, Rect, Size};
    pub use crate::node::RenderCtx;
    pub use crate::node::{event_children, paint_children, DirtyRegion, EventCx, Measure, Node};
    pub use crate::render::{Canvas, FramebufferCanvas, Radii};
    pub use crate::signal::SubscriptionHandle;
    pub use crate::text::{FontId, Fonts, TextRun};
}
