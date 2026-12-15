// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every widget type, in one flat module: each is built with its constructor
//! and chained setters, `.lipos` lowers to the same calls.
//!
//! Widgets take `Value<T>`/`Signal<T>` properties and `Fn` callbacks; a signal
//! change repaints only the widget that reads it.

pub(crate) mod animate;
pub(crate) mod bar_chart;
pub(crate) mod button;
pub(crate) mod card;
pub(crate) mod checkbox;
pub(crate) mod combo_box;
pub(crate) mod date_picker;
pub(crate) mod decoration;
pub(crate) mod dialog;
pub(crate) mod divider;
pub(crate) mod drawing;
mod drop_area;
#[cfg(test)]
mod drop_area_tests;
pub(crate) mod dropdown;
pub(crate) mod editor;
pub(crate) mod flex_box;
pub(crate) mod grid;
mod grid_tracks;
pub(crate) mod group_box;
pub(crate) mod image;
pub(crate) mod key_area;
pub(crate) mod line_chart;
pub(crate) mod list_view;
pub(crate) mod markdown;
pub(crate) mod menu;
mod message_list;
#[cfg(test)]
mod message_list_bench;
#[cfg(test)]
mod message_list_tests;
pub(crate) mod mnemonic;
pub(crate) mod model_rows;
pub(crate) mod plain_text;
pub(crate) mod popup_anchor;
pub(crate) mod progress_bar;
#[cfg(feature = "qr")]
pub(crate) mod qr_code;
pub(crate) mod radio_group;
pub(crate) mod repeat;
pub(crate) mod scroll_area;
mod selectable_area;
mod selectable_area_input;
#[cfg(test)]
mod selectable_area_tests;
pub(crate) mod shortcut_area;
pub(crate) mod slider;
pub(crate) mod space;
pub(crate) mod spin_box;
pub(crate) mod spinner;
pub(crate) mod splitter;
pub(crate) mod stack;
pub(crate) mod style;
#[cfg(feature = "svg")]
pub(crate) mod svg;
pub(crate) mod switch;
mod tab_bar;
pub(crate) mod tab_widget;
pub(crate) mod table;
pub(crate) mod text;
pub(crate) mod text_edit;
mod text_edit_keys;
mod text_edit_view;
pub(crate) mod time_picker;
pub(crate) mod timer;
pub(crate) mod toast;
pub(crate) mod tooltip;
pub(crate) mod touch_area;
mod transform;
#[cfg(test)]
mod transform_tests;
pub(crate) mod when;
mod window_chrome;
#[cfg(test)]
mod window_chrome_tests;

pub use animate::Animate;
pub use bar_chart::BarChart;
pub use button::Button;
pub use card::Card;
pub use checkbox::Checkbox;
pub use combo_box::ComboBox;
pub use date_picker::DatePicker;
pub use decoration::Decoration;
pub use dialog::Dialog;
pub use divider::Divider;
pub use drawing::Drawing;
pub use drop_area::DropArea;
pub use dropdown::Dropdown;
pub use flex_box::{AlignContent, AlignItems, FlexBox, FlexDirection, FlexItem, FlexWrap, Justify};
pub use grid::Grid;
pub use group_box::GroupBox;
pub use image::{Fit, Image};
pub use key_area::{KeyArea, KeyEvent};
pub use line_chart::{LineChart, Series};
pub use list_view::{ListDataProvider, ListView, VecProvider, VirtualListView};
pub use markdown::{CodeStyle, Markdown, MarkdownSource};
pub use menu::{ContextMenuArea, Menu, MenuBar, MenuItem};
pub use message_list::{KeyedProvider, MessageList, MessageListHandle, ModelRows, ScrollAlign};
pub use plain_text::Text;
pub use popup_anchor::PopupAnchor;
pub use progress_bar::{Orientation, ProgressBar};
#[cfg(feature = "qr")]
pub use qr_code::{QrCode, QrErrorCorrection};
pub use radio_group::RadioGroup;
pub use scroll_area::ScrollArea;
pub use selectable_area::{CopiedText, SelectableArea};
pub use shortcut_area::ShortcutArea;
pub use slider::Slider;
pub use space::Space;
pub use spin_box::SpinBox;
pub use spinner::Spinner;
pub use splitter::Splitter;
pub use stack::{Align, Stack};
#[cfg(feature = "svg")]
pub use svg::Svg;
pub use switch::Switch;
pub use tab_widget::TabWidget;
pub use table::{TableColumn, TableView};
pub use text::{RichText, SelectableText, TextSpan};
pub use text_edit::TextEdit;
pub use time_picker::TimePicker;
pub use timer::Timer;
pub use toast::{Toast, ToastConfig, ToastId, ToastKind};
pub use tooltip::Tooltip;
pub use touch_area::TouchArea;
pub use transform::Transform;
pub use when::When;
pub use window_chrome::{DragRegion, ResizeBorder, TitleBarButtons};

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
pub(crate) mod value_tests;
