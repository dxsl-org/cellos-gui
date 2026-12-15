// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown: a bounded GFM parser and the `Markdown` widget.

mod access;
mod block_layout;
mod code;
mod doc;
mod flatten;
mod paint;
pub(crate) mod parse;
mod relayout;
mod select;
mod source;
mod table;
mod view;

pub use code::CodeStyle;
pub use source::MarkdownSource;
pub use view::Markdown;

#[cfg(test)]
mod footnote_stream_tests;
#[cfg(test)]
mod footnote_tests;
#[cfg(test)]
mod footnote_view_tests;
#[cfg(test)]
mod gfm_tests;
#[cfg(test)]
mod markdown_tests;
#[cfg(test)]
mod parse_tests;
