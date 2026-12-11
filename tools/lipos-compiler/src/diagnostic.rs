// SPDX-License-Identifier: MIT OR Apache-2.0
//! Errors in `.lipos` source: a message at a byte span, printed with the line
//! it points into.

use std::fmt;
use std::ops::Range;

/// One error in a `.lipos` source.
///
/// `Display` prints `file:line:col: message`, then the source line with
/// the span underlined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// The file the source came from ([`Options::file`](crate::Options::file)).
    pub file: Option<String>,
    /// Byte range of the offending text in the source.
    pub span: Range<usize>,
    /// 1-based line of `span.start`.
    pub line: usize,
    /// 1-based column of `span.start`, in characters.
    pub column: usize,
    /// What is wrong, and where possible how to fix it.
    pub message: String,
    /// The source line containing `span.start`, without its line break.
    pub source_line: String,
}

impl Diagnostic {
    /// A diagnostic for `span` of `src`; the span is clamped to `src`.
    pub(crate) fn new(src: &str, span: Range<usize>, message: impl Into<String>) -> Self {
        let start = floor_char_boundary(src, span.start.min(src.len()));
        let end = floor_char_boundary(src, span.end.clamp(start, src.len()));
        let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = src[start..].find('\n').map_or(src.len(), |i| start + i);
        Self {
            file: None,
            span: start..end,
            line: src[..start].matches('\n').count() + 1,
            column: src[line_start..start].chars().count() + 1,
            message: message.into(),
            source_line: src[line_start..line_end].trim_end_matches('\r').to_string(),
        }
    }
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.as_deref().unwrap_or("<lipos>");
        writeln!(f, "{file}:{}:{}: {}", self.line, self.column, self.message)?;
        let number = self.line.to_string();
        let pad = " ".repeat(number.len());
        // The underline covers the span on this line, at least one character.
        let width = self
            .source_line
            .chars()
            .skip(self.column - 1)
            .take(self.span.len().max(1))
            .count()
            .max(1);
        writeln!(f, "{pad} |")?;
        writeln!(f, "{number} | {}", self.source_line)?;
        write!(
            f,
            "{pad} | {}{}",
            " ".repeat(self.column - 1),
            "^".repeat(width)
        )
    }
}

impl std::error::Error for Diagnostic {}
