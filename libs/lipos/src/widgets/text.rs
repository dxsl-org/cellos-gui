// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rich text: `TextSpan`, word wrapping, and the `RichText` widget.

extern crate alloc;

mod link;
mod rich_text;
mod span;
pub(crate) mod wrap;

pub(crate) use link::{link_at, link_press, LinkPress};

pub use rich_text::RichText;

/// Receives the URL of a pressed link.
pub(crate) type LinkHandler = Option<alloc::boxed::Box<dyn Fn(&str)>>;
pub use span::TextSpan;

#[cfg(test)]
mod rich_text_tests;
