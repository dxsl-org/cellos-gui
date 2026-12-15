// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rich text: `TextSpan`, paragraph layout, and the `RichText` widget.

extern crate alloc;

mod link;
pub(crate) mod paragraph;
mod paragraph_bidi;
mod paragraph_paint;
mod paragraph_select;
mod rich_text;
pub(crate) mod selection;
mod span;

pub(crate) use link::{link_press, LinkPress};
pub(crate) use span::plain_text;

pub use rich_text::RichText;
pub use selection::SelectableText;

/// Receives the URL of a pressed link.
pub(crate) type LinkHandler = Option<alloc::boxed::Box<dyn Fn(&str)>>;
pub use span::TextSpan;

#[cfg(test)]
mod paragraph_tests;
#[cfg(test)]
mod rich_text_tests;
