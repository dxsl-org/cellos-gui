// SPDX-License-Identifier: MIT OR Apache-2.0
//! Finding the end of a `rust { .. }` escape: the brace that closes it, read
//! the way rustc reads Rust, so braces in strings, chars and comments do not
//! count.

use crate::diagnostic::Diagnostic;

/// Index of the `}` matching the `{` at `open`.
pub(crate) fn rust_block_end(src: &str, open: usize, end: usize) -> Result<usize, Diagnostic> {
    let bytes = src.as_bytes();
    let unclosed = || Diagnostic::new(src, open..open + 1, "this `rust {` block is never closed");
    let mut depth = 0usize;
    let mut i = open;
    while i < end {
        let rest = &src[i..end];
        match bytes[i] {
            b'{' => (depth, i) = (depth + 1, i + 1),
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
                i += 1;
            }
            b'"' => i = quoted_end(bytes, i + 1, end).ok_or_else(unclosed)?,
            b'\'' => i = char_or_lifetime_end(bytes, i, end),
            b'/' if rest.starts_with("//") => i = rest.find('\n').map_or(end, |n| i + n),
            b'/' if rest.starts_with("/*") => {
                i = block_comment_end(src, i, end).ok_or_else(unclosed)?
            }
            b'r' | b'b' if raw_string_hashes(rest).is_some() => {
                let (prefix, hashes) = raw_string_hashes(rest).unwrap_or_default();
                let close = format!("\"{}", "#".repeat(hashes));
                let body = i + prefix;
                i = src[body..end].find(&close).ok_or_else(unclosed)? + body + close.len();
            }
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                // A whole identifier, so `br"` inside `abr"` is not a string.
                while i < end && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    Err(unclosed())
}

/// Past the closing `"` of a string whose body starts at `i`.
fn quoted_end(bytes: &[u8], mut i: usize, end: usize) -> Option<usize> {
    while i < end {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// Past a char literal (`'x'`, `'\n'`, `'{'`) or a lifetime (`'a`).
fn char_or_lifetime_end(bytes: &[u8], i: usize, end: usize) -> usize {
    if bytes.get(i + 1) == Some(&b'\\') {
        let mut j = i + 2;
        while j < end && bytes[j] != b'\'' {
            j += 1;
        }
        return (j + 1).min(end);
    }
    // One (possibly multi-byte) character, then the closing quote.
    let width = bytes.get(i + 1).map_or(1, |b| match b.leading_ones() {
        0 => 1,
        n => n as usize,
    });
    if bytes.get(i + 1 + width) == Some(&b'\'') {
        i + 2 + width
    } else {
        i + 1
    }
}

/// Past the `*/` closing the (possibly nested) comment at `i`.
fn block_comment_end(src: &str, mut i: usize, end: usize) -> Option<usize> {
    let mut depth = 0;
    while i < end {
        let rest = &src[i..end];
        if rest.starts_with("/*") {
            depth += 1;
            i += 2;
        } else if rest.starts_with("*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// For a raw string start (`r"`, `r#"`, `br#"`): bytes up to and including
/// the opening quote, and the number of `#`.
fn raw_string_hashes(rest: &str) -> Option<(usize, usize)> {
    let after_b = rest.strip_prefix('b').unwrap_or(rest);
    let after_r = after_b.strip_prefix('r')?;
    let hashes = after_r.bytes().take_while(|&b| b == b'#').count();
    (after_r.as_bytes().get(hashes) == Some(&b'"'))
        .then_some((rest.len() - after_r.len() + hashes + 1, hashes))
}
