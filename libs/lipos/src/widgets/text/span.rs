// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TextSpan` — one run of styled text inside a `RichText` or a Markdown block.

extern crate alloc;
use alloc::string::String;

use crate::canvas::Color;

/// A run of text with one style.
///
/// `None` colours resolve against the theme at paint time: text uses the
/// widget's default (theme `text_primary`), links `reader_link`, and code
/// spans get a `button_normal` chip. Bold draws the semi-bold face, italic the
/// italic face, code the monospace face (bold code: its bold face).
#[derive(Clone, Debug, PartialEq)]
pub struct TextSpan {
    /// Text of the run.
    pub text: String,
    /// Text colour; `None` uses the widget default.
    pub color: Option<Color>,
    /// Background fill behind the run; `None` draws none.
    pub bg_color: Option<Color>,
    /// Bold: the semi-bold face.
    pub bold: bool,
    /// Italic: the italic face (code stays upright).
    pub italic: bool,
    /// Inline code: drawn on a `button_normal` chip.
    pub code: bool,
    /// Size in pixels; `None` uses the widget's size. Clamped to the font's
    /// supported range when laid out.
    pub size_px: Option<f32>,
    /// Reported to `on_link` when pressed; the widget never opens it.
    pub link: Option<String>,
    /// Struck through.
    pub strike: bool,
    /// An inline image: its source as written (the widget never fetches
    /// it); `text` is the alt text, drawn in its place.
    pub image: Option<String>,
    /// Superscript: drawn at three quarters of its size, raised a third of
    /// its size above the baseline (a footnote reference).
    pub superscript: bool,
}

impl TextSpan {
    /// Unstyled text.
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
            strike: false,
            image: None,
            superscript: false,
        }
    }

    /// Struck-through text.
    pub fn strike(text: impl Into<String>) -> Self {
        Self {
            strike: true,
            ..Self::plain(text)
        }
    }

    /// An inline image `src` with alt text `alt`.
    pub fn image(alt: impl Into<String>, src: impl Into<String>) -> Self {
        Self {
            image: Some(src.into()),
            ..Self::plain(alt)
        }
    }

    /// Bold text.
    pub fn bold(text: impl Into<String>) -> Self {
        Self {
            bold: true,
            ..Self::plain(text)
        }
    }

    /// Italic text.
    pub fn italic(text: impl Into<String>) -> Self {
        Self {
            italic: true,
            ..Self::plain(text)
        }
    }

    /// Inline code text.
    pub fn code(text: impl Into<String>) -> Self {
        Self {
            code: true,
            ..Self::plain(text)
        }
    }

    /// Text reporting `url` to the widget's link handler when clicked.
    pub fn link(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            link: Some(url.into()),
            ..Self::plain(text)
        }
    }

    /// Text colour, replacing the widget default.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Background fill behind the run.
    pub fn background(mut self, bg: Color) -> Self {
        self.bg_color = Some(bg);
        self
    }

    /// Size in pixels, clamped to the font's supported range at layout.
    pub fn size(mut self, size_px: f32) -> Self {
        self.size_px = Some(size_px);
        self
    }

    /// Superscript: smaller and raised above the baseline.
    pub fn superscript(mut self) -> Self {
        self.superscript = true;
        self
    }
}

impl TextSpan {
    /// The bundled face this span draws with.
    pub(crate) fn font(&self) -> crate::text::FontId {
        use crate::text::FontId;
        match (self.code, self.bold, self.italic) {
            (true, true, _) => FontId::MONO_BOLD,
            (true, false, _) => FontId::MONO,
            (false, false, false) => FontId::UI,
            (false, true, false) => FontId::UI_SEMIBOLD,
            (false, false, true) => FontId::UI_ITALIC,
            (false, true, true) => FontId::UI_SEMIBOLD_ITALIC,
        }
    }
}

/// The text of `spans` run together, as a reader hears it.
pub(crate) fn plain_text(spans: &[TextSpan]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}
