// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every widget type, in one flat module. Build them with the functions in
//! [`build`](crate::build) or their own constructors.
//!
//! Widgets take `Value<T>`/`Signal<T>` properties and `Fn` callbacks; a signal
//! change repaints only the widget that reads it.

pub(crate) mod bar_chart;
pub(crate) mod button;
pub(crate) mod card;
pub(crate) mod checkbox;
pub(crate) mod dialog;
pub(crate) mod divider;
pub(crate) mod drawing;
pub(crate) mod dropdown;
pub(crate) mod flex_box;
pub(crate) mod image;
pub(crate) mod label;
pub(crate) mod line_chart;
pub(crate) mod list_view;
pub(crate) mod markdown;
pub(crate) mod progress_bar;
pub(crate) mod scroll_area;
pub(crate) mod slider;
pub(crate) mod space;
pub(crate) mod style;
pub(crate) mod text;
pub(crate) mod text_edit;
pub(crate) mod toast;
pub(crate) mod touch_area;
pub(crate) mod when;

pub use bar_chart::BarChart;
pub use button::Button;
pub use card::Card;
pub use checkbox::Checkbox;
pub use dialog::Dialog;
pub use divider::Divider;
pub use drawing::Drawing;
pub use dropdown::Dropdown;
pub use flex_box::{AlignContent, AlignItems, FlexBox, FlexDirection, FlexItem, FlexWrap, Justify};
pub use image::Image;
pub use label::Label;
pub use line_chart::{LineChart, Series};
pub use list_view::{ListDataProvider, ListView, VecProvider, VirtualListView};
pub use markdown::Markdown;
pub use progress_bar::{Orientation, ProgressBar};
pub use scroll_area::ScrollArea;
pub use slider::Slider;
pub use space::Space;
pub use text::{RichText, TextSpan};
pub use text_edit::TextEdit;
pub use toast::{Toast, ToastConfig, ToastKind};
pub use touch_area::TouchArea;
pub use when::When;

#[cfg(test)]
mod layout_tests;
