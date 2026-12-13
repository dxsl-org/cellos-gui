// SPDX-License-Identifier: MIT OR Apache-2.0
//! Code blocks: their text as monospace spans, coloured by the app's
//! highlighter when it has one.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::ops::Range;

use crate::canvas::Color;
use crate::widgets::text::TextSpan;

/// How a highlighter styles a range of code.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CodeStyle {
    /// Text colour; `None` keeps the default.
    pub color: Option<Color>,
    /// Bold: the monospace bold face.
    pub bold: bool,
    /// Italic (monospace has no italic face: drawn upright).
    pub italic: bool,
}

/// Styles ranges of a code block: called with the fence's language (empty if
/// none) and the code; ranges are byte ranges of the code, in any order
/// (overlapping or broken ranges are skipped).
pub(crate) type Highlighter = Rc<dyn Fn(&str, &str) -> Vec<(Range<usize>, CodeStyle)>>;

/// `text` (its last newline dropped) as code spans: plain, or styled by
/// `highlight`.
pub(crate) fn code_spans(lang: &str, text: &str, highlight: Option<&Highlighter>) -> Vec<TextSpan> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let plain = |s: &str| TextSpan::code(String::from(s));
    let Some(highlight) = highlight else {
        return alloc::vec![plain(text)];
    };
    let mut ranges = highlight(lang, text);
    ranges.sort_by_key(|(r, _)| r.start);
    let mut spans = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut at = 0;
    for (range, style) in ranges {
        let valid = range.start >= at
            && range.start < range.end
            && range.end <= text.len()
            && text.is_char_boundary(range.start)
            && text.is_char_boundary(range.end);
        if !valid {
            continue;
        }
        if range.start > at {
            spans.push(plain(&text[at..range.start]));
        }
        let mut span = plain(&text[range.clone()]);
        span.color = style.color;
        span.bold = style.bold;
        span.italic = style.italic;
        spans.push(span);
        at = range.end;
    }
    if at < text.len() || spans.is_empty() {
        spans.push(plain(&text[at..]));
    }
    spans
}
