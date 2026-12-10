// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown: a bounded parser and the `Markdown` widget.

mod block_layout;
mod paint;
mod parse;
mod view;

pub use view::Markdown;

#[cfg(test)]
mod markdown_tests;
