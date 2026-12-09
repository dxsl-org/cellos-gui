// SPDX-License-Identifier: MIT
//! The Rust builder: one function per widget, returning the widget itself.
//!
//! ```rust,ignore
//! use viui::prelude::*;
//! let count = Signal::new(0);
//! let c = count.clone();
//! let ui = viui::column![
//!     text(count.map(|n| alloc::format!("Count: {n}"))),
//!     button("Increment").on_click(move || c.update(|n| *n += 1)),
//! ]
//! .padding(16.0)
//! .spacing(8.0);
//! ```
//!
//! Properties take a `Value<T>`: a constant, a shared `Signal<T>` (or `&Signal<T>`)
//! or a `Computed<T>`. Containers take anything that is a widget (`IntoNode`).
//! `.vi` files compile to exactly these calls.

extern crate alloc;
use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};

use crate::layout::Rect;
use crate::node::ViNode;
use crate::node_widgets::{
    button::Button,
    canvas::Canvas,
    card::Card,
    checkbox::CheckBox,
    divider::Divider,
    dropdown::DropDown,
    flex_box::FlexBox,
    image::Image,
    label::Label,
    list_view::ListView,
    markdown::Markdown,
    progress_bar::ProgressBar,
    scroll_area::ScrollArea,
    slider::Slider,
    space::Space,
    text::{RichText, TextSpan},
    text_edit::TextEdit,
    touch_area::TouchArea,
};
use crate::overlay::OverlayActionQueue;
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;
use crate::value::Value;

/// `ui::column![..]` / `ui::row![..]` when the module is imported as
/// `use viui::build as ui;` (as `.vi` output does).
pub use crate::{column, row};

/// Anything that can sit in a container: every widget, or an already boxed one.
pub trait IntoNode {
    fn into_node(self) -> Box<dyn ViNode>;
}

impl<N: ViNode> IntoNode for N {
    fn into_node(self) -> Box<dyn ViNode> {
        Box::new(self)
    }
}

impl IntoNode for Box<dyn ViNode> {
    fn into_node(self) -> Box<dyn ViNode> {
        self
    }
}

/// Text in the theme's text colour; `.color(..)` overrides it.
pub fn text(value: impl Into<Value<String>>) -> Label {
    Label::new(value)
}

/// A push button; `.on_click(..)` sets what it does.
pub fn button(label: impl Into<String>) -> Button {
    Button::new(label, || {})
}

pub fn checkbox(checked: impl Into<Value<bool>>) -> CheckBox {
    CheckBox::new(checked)
}

/// A horizontal slider over `[0.0, 1.0]`.
pub fn slider(value: impl Into<Value<f32>>) -> Slider {
    Slider::new(value)
}

/// A progress bar over `[0.0, 1.0]`.
pub fn progress(value: impl Into<Value<f32>>) -> ProgressBar {
    ProgressBar::new(value)
}

pub fn text_edit(text: impl Into<Value<String>>) -> TextEdit {
    TextEdit::new(text)
}

/// A scrollable list of strings.
pub fn list(items: impl Into<Value<Vec<String>>>) -> ListView {
    ListView::new(items)
}

/// A BGRA image of `width` × `height` pixels.
pub fn image(data: Signal<Option<Arc<[u8]>>>, width: u32, height: u32) -> Image {
    Image::new(data, width, height)
}

/// Empty space of a fixed size.
pub fn space(width: f32, height: f32) -> Space {
    Space::new(width, height)
}

pub fn card(child: impl IntoNode) -> Card {
    Card::new(child.into_node())
}

/// A vertically scrolling viewport around `child`.
pub fn scroll(child: impl IntoNode) -> ScrollArea {
    ScrollArea::new(child.into_node())
}

/// Tap and drag callbacks around `child`.
pub fn touch(child: impl IntoNode) -> TouchArea {
    TouchArea::new(child.into_node())
}

/// A drop-down picker; its popup is an overlay pushed through `queue`
/// (`ViApp::action_queue`).
pub fn dropdown(
    selected: Signal<String>,
    items: Vec<String>,
    queue: OverlayActionQueue,
) -> DropDown {
    DropDown::new(selected, items, queue)
}

/// Wrapped, styled text; `.on_link(|url| ..)` reports pressed links.
pub fn rich_text(spans: impl Into<Value<Vec<TextSpan>>>) -> RichText {
    RichText::new(spans)
}

/// A rendered Markdown document. Parsing and layout are linear in the
/// source and links are only reported to `.on_link`; memory grows with the
/// document (several times its size), so cap untrusted sources before showing
/// them.
pub fn markdown(source: impl Into<Value<String>>) -> Markdown {
    Markdown::new(source)
}

/// A horizontal rule.
pub fn divider() -> Divider {
    Divider::horizontal()
}

/// A flexbox laying its children out left to right.
pub fn flex_row() -> FlexBox {
    FlexBox::row()
}

/// A flexbox laying its children out top to bottom.
pub fn flex_column() -> FlexBox {
    FlexBox::column()
}

/// Free drawing inside the tree: `paint` draws into the canvas's bounds
/// (clipped to them) with the theme and fonts at hand.
pub fn canvas(paint: impl Fn(&mut RenderCtx<'_>, Rect) + 'static) -> Canvas {
    Canvas::new(paint)
}

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "vi_eject_tests.rs"]
mod vi_eject_tests;
