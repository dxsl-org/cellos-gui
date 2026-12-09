// SPDX-License-Identifier: MIT
//! `TextSpan` — one run of styled text inside a `RichText` or a Markdown block.

extern crate alloc;
use alloc::string::String;

use crate::canvas::Color;

/// A run of text with one style.
///
/// `None` colours resolve against the theme at paint time: text uses the
/// widget's default (theme `text_primary`), links `reader_link`, and code
/// spans get a `button_normal` chip. Bold and italic are kept for callers and
/// future faces; the bundled font has one weight, so they draw like plain text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSpan {
    pub text: String,
    pub color: Option<Color>,
    pub bg_color: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    /// Size in pixels; `None` uses the widget's size. Clamped to the font's
    /// supported range when laid out.
    pub size_px: Option<f32>,
    /// Reported to `on_link` when pressed; the widget never opens it.
    pub link: Option<String>,
}

impl TextSpan {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: None,
            bg_color: None,
            bold: false,
            italic: false,
            code: false,
            size_px: None,
            link: None,
        }
    }

    pub fn bold(text: impl Into<String>) -> Self {
        Self {
            bold: true,
            ..Self::plain(text)
        }
    }

    pub fn italic(text: impl Into<String>) -> Self {
        Self {
            italic: true,
            ..Self::plain(text)
        }
    }

    pub fn code(text: impl Into<String>) -> Self {
        Self {
            code: true,
            ..Self::plain(text)
        }
    }

    pub fn link(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            link: Some(url.into()),
            ..Self::plain(text)
        }
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn background(mut self, bg: Color) -> Self {
        self.bg_color = Some(bg);
        self
    }

    pub fn size(mut self, size_px: f32) -> Self {
        self.size_px = Some(size_px);
        self
    }
}
