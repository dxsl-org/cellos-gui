// SPDX-License-Identifier: MIT OR Apache-2.0
//! One source line consumed by columns, and the block-start scanners.
//!
//! Tabs stop every 4 columns; a container may consume part of a tab, and the
//! rest of it counts as spaces of the content (CommonMark §2.2).

/// A line being consumed left to right.
pub(super) struct Line<'a> {
    /// The line without its line ending.
    pub text: &'a str,
    /// Byte offset of the line in the parsed source.
    pub start: usize,
    /// Byte offset of the cursor in `text`.
    pub pos: usize,
    /// Column of the cursor.
    pub col: usize,
    /// The cursor sits on a tab whose first columns were consumed.
    pub partial_tab: bool,
    /// First non-space byte at or after `pos`, and its column.
    pub nonspace: usize,
    pub nonspace_col: usize,
    /// Columns of white space before `nonspace`.
    pub indent: usize,
    /// Nothing but white space from `pos` on.
    pub blank: bool,
}

impl<'a> Line<'a> {
    pub fn new(text: &'a str, start: usize) -> Self {
        let mut line = Self {
            text,
            start,
            pos: 0,
            col: 0,
            partial_tab: false,
            nonspace: 0,
            nonspace_col: 0,
            indent: 0,
            blank: true,
        };
        line.find_nonspace();
        line
    }

    /// Recompute `nonspace`, `indent` and `blank` from the cursor.
    pub fn find_nonspace(&mut self) {
        let bytes = self.text.as_bytes();
        let (mut i, mut col) = (self.pos, self.col);
        while let Some(&b) = bytes.get(i) {
            match b {
                b' ' => col += 1,
                b'\t' => col += 4 - col % 4,
                _ => break,
            }
            i += 1;
        }
        self.nonspace = i;
        self.nonspace_col = col;
        self.indent = col - self.col;
        self.blank = i == bytes.len();
    }

    pub fn advance_to_nonspace(&mut self) {
        self.pos = self.nonspace;
        self.col = self.nonspace_col;
        self.partial_tab = false;
        self.find_nonspace();
    }

    /// Advance `count` columns (a tab may be split) or, with `columns` false,
    /// `count` bytes.
    pub fn advance(&mut self, mut count: usize, columns: bool) {
        let bytes = self.text.as_bytes();
        while count > 0 {
            let Some(&b) = bytes.get(self.pos) else {
                break;
            };
            if b == b'\t' {
                let to_tab = 4 - self.col % 4;
                if columns {
                    self.partial_tab = to_tab > count;
                    let step = to_tab.min(count);
                    self.col += step;
                    if !self.partial_tab {
                        self.pos += 1;
                    }
                    count -= step;
                } else {
                    self.partial_tab = false;
                    self.col += to_tab;
                    self.pos += 1;
                    count -= 1;
                }
            } else {
                self.partial_tab = false;
                self.pos += 1;
                self.col += 1;
                count -= 1;
            }
        }
        self.find_nonspace();
    }

    /// The byte at `nonspace + n`.
    pub fn peek(&self, n: usize) -> Option<u8> {
        self.text.as_bytes().get(self.nonspace + n).copied()
    }

    /// The cursor is on a space or tab.
    pub fn on_space(&self) -> bool {
        self.text
            .as_bytes()
            .get(self.pos)
            .copied()
            .is_some_and(is_space)
    }

    /// Text from `nonspace` on.
    pub fn rest(&self) -> &'a str {
        &self.text[self.nonspace..]
    }

    /// Absolute offset of the cursor.
    pub fn abs(&self) -> usize {
        self.start + self.pos
    }

    /// Absolute end of the line.
    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }

    /// The content from the cursor on, with the unconsumed columns of a split
    /// tab as spaces.
    pub fn push_rest(&self, out: &mut alloc::string::String) {
        let mut pos = self.pos;
        if self.partial_tab {
            pos += 1;
            for _ in 0..4 - self.col % 4 {
                out.push(' ');
            }
        }
        out.push_str(&self.text[pos..]);
    }
}

pub(super) fn is_space(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

fn rest_blank(s: &[u8]) -> bool {
    s.iter().all(|&b| is_space(b))
}

/// `***`, `---`, `___`: three or more of one character, spaces between.
pub(super) fn thematic_break(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some(&ch) = bytes.first().filter(|b| matches!(b, b'*' | b'-' | b'_')) else {
        return false;
    };
    let mut count = 0;
    for &b in bytes {
        if b == ch {
            count += 1;
        } else if !is_space(b) {
            return false;
        }
    }
    count >= 3
}

/// An ATX heading: its level and the content, closing `#`s removed.
pub(super) fn atx_heading(s: &str) -> Option<(u8, &str)> {
    let level = s.bytes().take_while(|&b| b == b'#').count();
    let after = s.as_bytes().get(level).copied();
    if !(1..=6).contains(&level) || after.is_some_and(|b| !is_space(b)) {
        return None;
    }
    let mut content = s[level..].trim_matches(|c| c == ' ' || c == '\t');
    let hashes = content.bytes().rev().take_while(|&b| b == b'#').count();
    let before = content.len() - hashes;
    if hashes > 0 && (before == 0 || is_space(content.as_bytes()[before - 1])) {
        content = content[..before].trim_end_matches([' ', '\t']);
    }
    Some((level as u8, content))
}

/// An opening code fence: its character, length and info string.
pub(super) fn fence_open(s: &str) -> Option<(u8, usize, &str)> {
    let ch = *s.as_bytes().first().filter(|&&b| b == b'`' || b == b'~')?;
    let len = s.bytes().take_while(|&b| b == ch).count();
    let info = &s[len..];
    if len < 3 || (ch == b'`' && info.contains('`')) {
        return None;
    }
    Some((ch, len, info.trim_matches(|c| c == ' ' || c == '\t')))
}

/// A closing fence for an opening of `ch` repeated `len` times.
pub(super) fn fence_close(s: &str, ch: u8, len: usize) -> bool {
    let run = s.bytes().take_while(|&b| b == ch).count();
    run >= len && rest_blank(&s.as_bytes()[run..])
}

/// A setext underline: level 1 for `=`, 2 for `-`.
pub(super) fn setext_underline(s: &str) -> Option<u8> {
    let ch = *s.as_bytes().first().filter(|&&b| b == b'=' || b == b'-')?;
    let run = s.bytes().take_while(|&b| b == ch).count();
    rest_blank(&s.as_bytes()[run..]).then_some(if ch == b'=' { 1 } else { 2 })
}

/// A list marker at the start of `s`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Marker {
    pub ordered: bool,
    /// The bullet character, or the `.`/`)` after an ordered number.
    pub mark: u8,
    pub start: u32,
    /// Bytes the marker takes.
    pub width: usize,
}

pub(super) fn list_marker(s: &str) -> Option<Marker> {
    let bytes = s.as_bytes();
    let marker = match bytes.first()? {
        &b @ (b'-' | b'+' | b'*') => Marker {
            ordered: false,
            mark: b,
            start: 0,
            width: 1,
        },
        b'0'..=b'9' => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            let mark = *bytes.get(digits).filter(|&&b| b == b'.' || b == b')')?;
            if digits > 9 {
                return None;
            }
            Marker {
                ordered: true,
                mark,
                // Nine digits fit a u32.
                start: s[..digits].parse().unwrap_or(0),
                width: digits + 1,
            }
        }
        _ => return None,
    };
    match bytes.get(marker.width) {
        None => Some(marker),
        Some(&b) if is_space(b) => Some(marker),
        _ => None,
    }
}
