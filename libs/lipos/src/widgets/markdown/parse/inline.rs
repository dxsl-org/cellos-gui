// SPDX-License-Identifier: MIT OR Apache-2.0
//! Inline pass: text → pieces (text, code, delimiter runs, link brackets),
//! then emphasis resolution and spans (`emphasis.rs`).
//!
//! Linear in the text: every byte is scanned once, code-span closers are
//! found through a per-length index, emphasis uses `openers_bottom`, and
//! deactivating link openers is one counter.

extern crate alloc;
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use core::ops::Range;

mod note;

use super::emphasis::{render, Delims};
use super::footnote::Refs;
use super::link;
use crate::widgets::text::TextSpan;

/// Text and code refer to the scanner's arena, so a piece costs no
/// allocation of its own.
pub(super) enum Piece {
    Text(Range<usize>),
    Code(Range<usize>),
    Delim(Delim),
    /// An unmatched `[` or `![`.
    Bracket {
        image: bool,
    },
    LinkStart {
        url: String,
        image: bool,
    },
    LinkEnd,
    /// A reference to a defined footnote: its normalized label and the
    /// label as written.
    Footnote {
        label: String,
        text: String,
    },
}

pub(super) struct Delim {
    pub ch: u8,
    /// Characters still unmatched (shown as text).
    pub count: usize,
    pub orig: usize,
    pub can_open: bool,
    pub can_close: bool,
    /// Styles this run closes and opens, counted per `Style`.
    pub closes: [u32; 3],
    pub opens: [u32; 3],
}

struct Bracket {
    piece: usize,
    /// Source offset of the `[`.
    src: usize,
    image: bool,
    /// Last delimiter before the bracket.
    bottom: Option<usize>,
}

struct Scanner<'a, 'r> {
    text: &'a str,
    refs: &'a mut Refs<'r>,
    pos: usize,
    /// All text the pieces show; `arena[pending..]` has no piece yet.
    arena: String,
    pending: usize,
    pieces: Vec<Piece>,
    delims: Delims,
    brackets: Vec<Bracket>,
    /// Brackets below this index cannot open a link (a link holds none).
    link_floor: usize,
    /// Start offsets of backtick runs, by run length.
    ticks: Option<BTreeMap<usize, Vec<usize>>>,
}

/// Bytes that may start inline syntax; `h` and `w` (bare links) only after
/// a byte that may end a word.
fn special(prev: u8, b: u8) -> bool {
    match b {
        b'\\' | b'`' | b'*' | b'_' | b'~' | b'!' | b'[' | b']' | b'<' | b'&' | b'\n' => true,
        b'h' | b'w' => !prev.is_ascii_alphanumeric(),
        _ => false,
    }
}

/// How far a code span's closer is looked for by a plain scan before the
/// backtick-run index is built (keeps hostile input linear).
const TICK_SCAN: usize = 256;

/// Inline markup of one leaf's text into styled spans; adjacent text of one
/// style shares a span, and no span is empty except an image's. No footnote
/// is defined.
#[cfg(test)]
pub(crate) fn parse_inlines(text: &str) -> Vec<TextSpan> {
    parse_inlines_with(text, &mut Refs::new(&super::footnote::Labels::default()))
}

/// [`parse_inlines`], footnote references resolved by `refs`.
pub(super) fn parse_inlines_with(text: &str, refs: &mut Refs) -> Vec<TextSpan> {
    let mut s = Scanner {
        text,
        refs,
        pos: 0,
        arena: String::with_capacity(text.len()),
        pending: 0,
        pieces: Vec::with_capacity(16),
        delims: Delims::default(),
        brackets: Vec::new(),
        link_floor: 0,
        ticks: None,
    };
    s.run();
    s.flush();
    s.delims.process(&mut s.pieces, None);
    render(s.pieces, &s.arena)
}

impl Scanner<'_, '_> {
    fn run(&mut self) {
        let bytes = self.text.as_bytes();
        while let Some(&b) = bytes.get(self.pos) {
            match b {
                b'\\' => self.backslash(),
                b'`' => self.code_span(),
                b'*' | b'_' | b'~' => self.delim_run(b),
                b'!' if bytes.get(self.pos + 1) == Some(&b'[') => self.open_bracket(true),
                b'[' => self.open_bracket(false),
                b']' => self.close_bracket(),
                b'<' => self.angle_autolink(),
                b'&' => match link::entity(&self.text[self.pos..]) {
                    Some((decoded, len)) => {
                        self.arena.push(decoded);
                        self.pos += len;
                    }
                    None => self.literal(1),
                },
                b'\n' => self.newline(),
                b'h' | b'w' if self.pos == 0 || special(bytes[self.pos - 1], b) => {
                    self.bare_autolink()
                }
                _ => {
                    let from = self.pos + 1;
                    let end = bytes[from..]
                        .iter()
                        .zip(&bytes[self.pos..])
                        .position(|(&b, &prev)| special(prev, b))
                        .map_or(bytes.len(), |i| from + i);
                    self.literal(end - self.pos);
                }
            }
        }
    }

    fn literal(&mut self, len: usize) {
        self.arena.push_str(&self.text[self.pos..self.pos + len]);
        self.pos += len;
    }

    fn flush(&mut self) {
        if self.arena.len() > self.pending {
            self.pieces
                .push(Piece::Text(self.pending..self.arena.len()));
            self.pending = self.arena.len();
        }
    }

    /// Push `text` as a piece of its own, made by `piece`.
    fn push_text(&mut self, text: &str, piece: fn(Range<usize>) -> Piece) {
        self.flush();
        self.arena.push_str(text);
        self.pieces.push(piece(self.pending..self.arena.len()));
        self.pending = self.arena.len();
    }

    fn push(&mut self, piece: Piece) -> usize {
        self.flush();
        self.pieces.push(piece);
        self.pieces.len() - 1
    }

    fn char_before(&self, at: usize) -> char {
        self.text[..at].chars().next_back().unwrap_or('\n')
    }

    fn backslash(&mut self) {
        match self.text.as_bytes().get(self.pos + 1) {
            Some(b'\n') => {
                self.arena.push('\n');
                self.pos += 2;
                self.skip_indent();
            }
            Some(&b) if b.is_ascii_punctuation() => {
                self.arena.push(b as char);
                self.pos += 2;
            }
            _ => self.literal(1),
        }
    }

    fn skip_indent(&mut self) {
        let rest = &self.text.as_bytes()[self.pos..];
        self.pos += rest
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
    }

    /// A soft break becomes a space, a hard one (two spaces before) `\n`;
    /// spaces around the line end go.
    fn newline(&mut self) {
        let pending = &self.arena[self.pending..];
        let hard = pending.ends_with("  ");
        let kept = self.pending + pending.trim_end_matches([' ', '\t']).len();
        self.arena.truncate(kept);
        self.arena.push(if hard { '\n' } else { ' ' });
        self.pos += 1;
        self.skip_indent();
    }

    fn code_span(&mut self) {
        let bytes = self.text.as_bytes();
        let run = bytes[self.pos..].iter().take_while(|&&b| b == b'`').count();
        let open_end = self.pos + run;
        let close = match near_closer(bytes, open_end, run) {
            Ok(close) => close,
            Err(()) => {
                let ticks = self.ticks.get_or_insert_with(|| tick_runs(bytes));
                ticks.get(&run).and_then(|starts| {
                    let i = starts.partition_point(|&s| s < open_end);
                    starts.get(i).copied()
                })
            }
        };
        let Some(close) = close else {
            self.literal(run);
            return;
        };
        // Line ends become spaces; one space goes from each end of a span
        // that has other text.
        let mut code = &self.text[open_end..close];
        let b = code.as_bytes();
        let space = |c: u8| c == b' ' || c == b'\n';
        if b.len() >= 2 && space(b[0]) && space(b[b.len() - 1]) && !b.iter().all(|&c| space(c)) {
            code = &code[1..code.len() - 1];
        }
        self.flush();
        for (i, line) in code.split('\n').enumerate() {
            if i > 0 {
                self.arena.push(' ');
            }
            self.arena.push_str(line);
        }
        self.pieces
            .push(Piece::Code(self.pending..self.arena.len()));
        self.pending = self.arena.len();
        self.pos = close + run;
    }

    fn delim_run(&mut self, ch: u8) {
        let run = self.text.as_bytes()[self.pos..]
            .iter()
            .take_while(|&&b| b == ch)
            .count();
        if ch == b'~' && run > 2 {
            self.literal(run);
            return;
        }
        let before = self.char_before(self.pos);
        let after = self.text[self.pos + run..].chars().next().unwrap_or('\n');
        let (ws_b, ws_a) = (before.is_whitespace(), after.is_whitespace());
        let (p_b, p_a) = (punct(before), punct(after));
        let left = !ws_a && (!p_a || ws_b || p_b);
        let right = !ws_b && (!p_b || ws_a || p_a);
        // `_` and `~` do not open or close inside a word; `~~` opens before
        // any non-space (as pulldown-cmark and GitHub do).
        let (can_open, can_close) = match (ch, run) {
            (b'~', 2) => (!ws_a, right),
            (b'_' | b'~', _) => (left && (!right || p_b), right && (!left || p_a)),
            _ => (left, right),
        };
        let piece = self.push(Piece::Delim(Delim {
            ch,
            count: run,
            orig: run,
            can_open,
            can_close,
            closes: [0; 3],
            opens: [0; 3],
        }));
        self.delims.push(piece);
        self.pos += run;
    }

    fn open_bracket(&mut self, image: bool) {
        let piece = self.push(Piece::Bracket { image });
        let bottom = self.delims.tail();
        self.brackets.push(Bracket {
            piece,
            src: self.pos + usize::from(image),
            image,
            bottom,
        });
        self.pos += 1 + usize::from(image);
    }

    fn close_bracket(&mut self) {
        self.pos += 1;
        let Some(opener) = self.brackets.last() else {
            self.arena.push(']');
            return;
        };
        let active = opener.image || self.brackets.len() > self.link_floor;
        let link = if active && self.text.as_bytes().get(self.pos) == Some(&b'(') {
            link::inline_destination(self.text, self.pos)
        } else {
            None
        };
        let opener = self.brackets.pop().expect("checked above");
        self.link_floor = self.link_floor.min(self.brackets.len());
        let Some((url, end)) = link else {
            match self.refs.resolve(&self.text[opener.src..self.pos]) {
                Some(label) => self.footnote(opener, label),
                None => self.arena.push(']'),
            }
            return;
        };
        self.flush();
        self.delims.process(&mut self.pieces, opener.bottom);
        let image = opener.image;
        self.pieces[opener.piece] = Piece::LinkStart { url, image };
        self.pieces.push(Piece::LinkEnd);
        self.pos = end;
        if !image {
            self.link_floor = self.brackets.len();
        }
    }

    fn angle_autolink(&mut self) {
        match link::angle_autolink(&self.text[self.pos..]) {
            Some((url, label, len)) => {
                self.push_link(url, &label);
                self.pos += len;
            }
            None => self.literal(1),
        }
    }

    /// `www.` or `http(s)://` after white space, `*`, `_`, `~`, `(` or at the
    /// start (GFM extended autolinks).
    fn bare_autolink(&mut self) {
        let before = self.char_before(self.pos);
        let boundary = before.is_whitespace() || matches!(before, '*' | '_' | '~' | '(');
        match link::bare_autolink(&self.text[self.pos..]).filter(|_| boundary) {
            Some((url, len)) => {
                let text = self.text;
                self.push_link(url, &text[self.pos..self.pos + len]);
                self.pos += len;
            }
            None => self.literal(1),
        }
    }

    fn push_link(&mut self, url: String, label: &str) {
        self.push(Piece::LinkStart { url, image: false });
        self.push_text(label, Piece::Text);
        self.pieces.push(Piece::LinkEnd);
    }
}

/// CommonMark punctuation: ASCII punctuation, or a non-ASCII character that
/// is neither alphanumeric nor white space (Unicode P and S, approximated).
fn punct(c: char) -> bool {
    c.is_ascii_punctuation() || (!c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace())
}

/// A run of exactly `run` backticks within `TICK_SCAN` bytes of `from`:
/// `Ok(None)` if the text ends first without one, `Err` if the scan gave up.
fn near_closer(bytes: &[u8], from: usize, run: usize) -> Result<Option<usize>, ()> {
    let end = bytes.len().min(from + TICK_SCAN);
    let mut i = from;
    while i < end {
        if bytes[i] == b'`' {
            let len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if len == run {
                return Ok(Some(i));
            }
            i += len;
        } else {
            i += 1;
        }
    }
    if end == bytes.len() {
        Ok(None)
    } else {
        Err(())
    }
}

fn tick_runs(bytes: &[u8]) -> BTreeMap<usize, Vec<usize>> {
    let mut runs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            runs.entry(len).or_default().push(i);
            i += len;
        } else {
            i += 1;
        }
    }
    runs
}
