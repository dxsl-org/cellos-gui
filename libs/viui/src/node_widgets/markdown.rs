// SPDX-License-Identifier: MIT
//! Markdown: a bounded parser and the `Markdown` widget.

mod block_layout;
mod paint;
pub mod parse;
mod view;

pub use parse::{parse, parse_inlines, MarkdownBlock};
pub use view::Markdown;

#[cfg(test)]
mod markdown_tests;
