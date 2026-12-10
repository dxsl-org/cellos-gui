// SPDX-License-Identifier: MIT
//! The Rust builder: one function per widget, returning the widget itself.
//!
//! ```rust,ignore
//! use lipos::prelude::*;
//! let count = Signal::new(0);
//! let c = count.clone();
//! let ui = lipos::column![
//!     text(count.map(|n| alloc::format!("Count: {n}"))),
//!     button("Increment").on_click(move || c.update(|n| *n += 1)),
//! ]
//! .padding(16.0)
//! .gap(8.0);
//! ```
//!
//! Properties take a `Value<T>`: a constant, a shared `Signal<T>` (or `&Signal<T>`)
//! or a `Computed<T>`. Containers take anything that is a widget (`IntoNode`).
//! `.lps` files compile to exactly these calls.

extern crate alloc;
use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};

use crate::layout::{Length, Rect};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;
use crate::value::Value;
use crate::widgets::{
    Button, Card, Checkbox, Divider, Drawing, Dropdown, FlexBox, Image, Label, ListView, Markdown,
    ProgressBar, RichText, ScrollArea, Slider, Space, TextEdit, TextSpan, TouchArea, When,
};

/// `ui::column![..]` / `ui::row![..]` when the module is imported as
/// `use lipos::build as ui;` (as `.lps` output does).
pub use crate::{column, row};

/// Anything that can sit in a container: every widget, or an already boxed one.
pub trait IntoNode {
    /// Box `self` as a type-erased node.
    fn into_node(self) -> Box<dyn Node>;
}

impl<N: Node> IntoNode for N {
    fn into_node(self) -> Box<dyn Node> {
        Box::new(self)
    }
}

impl IntoNode for Box<dyn Node> {
    fn into_node(self) -> Box<dyn Node> {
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

/// A checkbox that toggles `checked` on click.
pub fn checkbox(checked: impl Into<Value<bool>>) -> Checkbox {
    Checkbox::new(checked)
}

/// A horizontal slider over `[0.0, 1.0]`.
pub fn slider(value: impl Into<Value<f32>>) -> Slider {
    Slider::new(value)
}

/// A progress bar over `[0.0, 1.0]`.
pub fn progress(value: impl Into<Value<f32>>) -> ProgressBar {
    ProgressBar::new(value)
}

/// A single-line text input editing `text`.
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

/// A tinted panel around `child`.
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

/// A drop-down picker; its list opens as a popup overlay.
pub fn dropdown(selected: Signal<String>, items: Vec<String>) -> Dropdown {
    Dropdown::new(selected, items)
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

/// `children` stacked top to bottom in a column that hugs them (what
/// `column!` builds); children that fill share the height left by the
/// earlier ones.
pub fn column_of(children: Vec<Box<dyn Node>>) -> FlexBox {
    let mut column = FlexBox::column().height(Length::Shrink);
    column.stack = true;
    column.with_children(children)
}

/// `children` side by side in a row that hugs them (what `row!` builds).
pub fn row_of(children: Vec<Box<dyn Node>>) -> FlexBox {
    let mut row = FlexBox::row().width(Length::Shrink);
    row.stack = true;
    row.with_children(children)
}

/// Free drawing inside the tree: `paint` draws into the canvas's bounds
/// (clipped to them) with the theme and fonts at hand.
pub fn drawing(paint: impl Fn(&mut RenderCtx<'_>, Rect) + 'static) -> Drawing {
    Drawing::new(paint)
}

/// `then` while `cond` holds; add `.otherwise(..)` for the other case. The
/// condition may be a signal: the shown branch follows it.
pub fn when(cond: impl Into<Value<bool>>, then: impl IntoNode) -> When {
    When::new(cond, then)
}

#[cfg(test)]
#[path = "build_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "lps_eject_tests.rs"]
mod lps_eject_tests;
