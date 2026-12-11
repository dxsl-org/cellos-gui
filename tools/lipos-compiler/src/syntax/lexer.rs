// SPDX-License-Identifier: MIT OR Apache-2.0
//! `.lipos` source → tokens. Tokens carry byte spans only; their text is sliced
//! from the source when needed, so nothing is rebuilt from pieces.

use super::rust_block::rust_block_end;
use crate::diagnostic::Diagnostic;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tok {
    /// `name`, also keywords (the parser tells them apart).
    Ident,
    /// `42`
    Int,
    /// `1.5`
    Float,
    /// A number with a unit or `%`: `16px`, `50%`.
    Dimension,
    /// `"…"`; the span includes the quotes.
    Str,
    /// `#rrggbb`
    Color,
    /// `rust { … }`; the span is the text between the braces.
    Rust,
    Punct(&'static str),
    Eof,
}

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub kind: Tok,
    pub span: Range<usize>,
}

/// Longest first, so `==` wins over `=`.
pub(crate) const PUNCT: &[&str] = &[
    "<=>", "::", ":=", "->", "==", "!=", "<=", ">=", "&&", "||", "=>", "+=", "-=", "@=", "#=", "{",
    "}", "(", ")", "[", "]", ";", ":", ",", ".", "?", "!", "+", "-", "*", "/", "%", "<", ">", "=",
    "@", "&", "|",
];

/// Tokens of `src[range]`, ending with `Eof`.
pub(crate) fn lex(src: &str, range: Range<usize>) -> Result<Vec<Token>, Diagnostic> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = range.start;
    let end = range.end;
    let tok = |kind, span| Token { kind, span };
    while i < end {
        let c = bytes[i];
        let start = i;
        if c.is_ascii_whitespace() {
            i += 1;
        } else if src[i..end].starts_with("//") {
            i = src[i..end].find('\n').map_or(end, |n| i + n);
        } else if src[i..end].starts_with("/*") {
            let close = src[i + 2..end].find("*/").ok_or_else(|| {
                Diagnostic::new(src, i..i + 2, "this block comment is never closed")
            })?;
            i += close + 4;
        } else if c == b'"' {
            i = string_end(src, i, end)?;
            tokens.push(tok(Tok::Str, start..i));
        } else if c == b'#' && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit) {
            i += 1;
            while i < end && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            tokens.push(tok(Tok::Color, start..i));
        } else if c.is_ascii_digit() {
            i = digits(bytes, i, end);
            let mut kind = Tok::Int;
            if i + 1 < end && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i = digits(bytes, i + 1, end);
                kind = Tok::Float;
            }
            if i < end && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'%') {
                i += 1;
                while i < end && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                kind = Tok::Dimension;
            }
            tokens.push(tok(kind, start..i));
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < end && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &src[start..i] == "rust" {
                let open = i + (src[i..end].len() - src[i..end].trim_start().len());
                if bytes.get(open) == Some(&b'{') {
                    let close = rust_block_end(src, open, end)?;
                    tokens.push(tok(Tok::Rust, open + 1..close));
                    i = close + 1;
                    continue;
                }
            }
            tokens.push(tok(Tok::Ident, start..i));
        } else if let Some(p) = PUNCT.iter().find(|p| src[i..end].starts_with(**p)) {
            i += p.len();
            tokens.push(tok(Tok::Punct(p), start..i));
        } else {
            let ch = src[i..].chars().next().unwrap_or('?');
            let message = if ch.is_ascii() {
                format!("unexpected character `{ch}`")
            } else {
                format!("unexpected character `{ch}`: names are ASCII letters, digits and `_`")
            };
            return Err(Diagnostic::new(src, i..i + ch.len_utf8(), message));
        }
    }
    tokens.push(tok(Tok::Eof, end..end));
    Ok(tokens)
}

fn digits(bytes: &[u8], mut i: usize, end: usize) -> usize {
    while i < end && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i
}

/// End (past the closing quote) of the string starting at `start`.
pub(crate) fn string_end(src: &str, start: usize, end: usize) -> Result<usize, Diagnostic> {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    while i < end {
        match bytes[i] {
            b'\\' if bytes.get(i + 1) == Some(&b'{') => i = interpolation_end(src, i + 2, end)?,
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            b'\n' => break,
            _ => i += 1,
        }
    }
    Err(Diagnostic::new(
        src,
        start..start + 1,
        "this string is never closed (strings end on the line they start)",
    ))
}

/// End (past the `}`) of the `\{ .. }` whose expression starts at `start`;
/// the expression may hold strings and braces of its own.
pub(crate) fn interpolation_end(src: &str, start: usize, end: usize) -> Result<usize, Diagnostic> {
    let bytes = src.as_bytes();
    let mut depth = 1;
    let mut i = start;
    while i < end {
        match bytes[i] {
            b'"' => i = string_end(src, i, end)?,
            b'{' => (depth, i) = (depth + 1, i + 1),
            b'}' if depth == 1 => return Ok(i + 1),
            b'}' => (depth, i) = (depth - 1, i + 1),
            b'\n' => break,
            _ => i += 1,
        }
    }
    Err(Diagnostic::new(
        src,
        start - 2..start,
        "this `\\{` is never closed with `}` on its line",
    ))
}

/// How a token reads in an error message.
pub(crate) fn describe(src: &str, token: &Token) -> String {
    match token.kind {
        Tok::Eof => "the end of the input".into(),
        Tok::Str => "a string".into(),
        Tok::Rust => "a `rust { .. }` block".into(),
        _ => format!("`{}`", &src[token.span.clone()]),
    }
}
