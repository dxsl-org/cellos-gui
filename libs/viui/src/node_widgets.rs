// SPDX-License-Identifier: MIT
//! ViUI typed widget structs — the Rust API over `ViNode`.
//!
//! Widgets take `Signal<T>` properties and `Box<dyn Fn()>` callbacks; a signal
//! change repaints only the widget that reads it.

pub mod bar_chart;
pub mod button;
pub mod canvas;
pub mod card;
pub mod checkbox;
pub mod column;
pub mod dialog;
pub mod divider;
pub mod dropdown;
pub mod flex_box;
pub mod image;
pub mod label;
pub mod line_chart;
pub mod list_view;
pub mod markdown;
pub mod progress_bar;
pub mod row;
pub mod scroll_area;
pub mod slider;
pub mod space;
pub(crate) mod style;
pub mod text;
pub mod text_edit;
pub mod toast;
pub mod touch_area;

pub use bar_chart::BarChart;
pub use card::Card;
pub use checkbox::CheckBox;
pub use dialog::Dialog;
pub use divider::Divider;
pub use dropdown::DropDown;
pub use flex_box::{AlignContent, AlignItems, FlexBox, FlexDirection, FlexItem, FlexWrap, Justify};
pub use image::Image;
pub use line_chart::{LineChart, Series};
pub use list_view::{ListDataProvider, ListView, VecProvider, VirtualListView};
pub use markdown::Markdown;
pub use scroll_area::ScrollArea;
pub use space::Space;
pub use text::{RichText, TextSpan};
pub use text_edit::TextEdit;
pub use toast::{Toast, ToastConfig, ToastKind};

#[cfg(test)]
mod layout_tests;
