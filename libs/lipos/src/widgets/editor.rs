// SPDX-License-Identifier: MIT OR Apache-2.0
//! Editing state of a text field, apart from the widget: caret, selection,
//! bounded undo and redo, and the edits themselves. The text lives in the
//! field's signal; every method takes it.

extern crate alloc;
use alloc::{collections::VecDeque, string::String, vec::Vec};
use core::ops::Range;

use lipos_text::typography::is_combining_mark;

/// Undo steps kept.
const UNDO_LIMIT: usize = 100;

/// Where a caret movement goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motion {
    /// One character (a base and its combining marks) back.
    Left,
    /// One character forward.
    Right,
    /// To the start of this or the previous word.
    WordLeft,
    /// To the end of this or the next word.
    WordRight,
    /// To the start of the line (after the previous `\n`).
    LineStart,
    /// To the end of the line (before the next `\n`).
    LineEnd,
    /// To the start of the text.
    Start,
    /// To the end of the text.
    End,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    text: String,
    cursor: usize,
    anchor: usize,
}

/// Caret, selection and history of one field. Offsets are UTF-8 byte
/// offsets on character boundaries; the selection runs between `anchor`
/// and `cursor`.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    pub cursor: usize,
    pub anchor: usize,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    /// The last edit was typing: further typing joins its undo step.
    typing: bool,
    /// Most characters the text may hold.
    pub max_chars: Option<usize>,
}

impl Editor {
    /// The selected byte range (empty: just a caret).
    pub fn selection(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.cursor != self.anchor
    }

    /// The selected text of `text`.
    pub fn selected<'t>(&self, text: &'t str) -> &'t str {
        text.get(self.selection()).unwrap_or("")
    }

    /// Snap caret and anchor onto `text` after it changed from outside.
    pub fn clamp(&mut self, text: &str) {
        self.cursor = floor(text, self.cursor);
        self.anchor = floor(text, self.anchor);
    }

    /// Move the caret to `pos`; with `extend` the selection grows to it.
    pub fn move_to(&mut self, text: &str, pos: usize, extend: bool) {
        self.cursor = floor(text, pos);
        if !extend {
            self.anchor = self.cursor;
        }
        self.typing = false;
    }

    /// Move by `motion`; without `extend` a selection collapses to the side
    /// the movement goes to.
    pub fn motion(&mut self, text: &str, motion: Motion, extend: bool) {
        let sel = self.selection();
        let to = match motion {
            Motion::Left if !extend && self.has_selection() => sel.start,
            Motion::Right if !extend && self.has_selection() => sel.end,
            Motion::Left => prev_char(text, self.cursor),
            Motion::Right => next_char(text, self.cursor),
            Motion::WordLeft => prev_word(text, self.cursor),
            Motion::WordRight => next_word(text, self.cursor),
            Motion::LineStart => text[..self.cursor].rfind('\n').map_or(0, |i| i + 1),
            Motion::LineEnd => text[self.cursor..]
                .find('\n')
                .map_or(text.len(), |i| self.cursor + i),
            Motion::Start => 0,
            Motion::End => text.len(),
        };
        self.move_to(text, to, extend);
    }

    pub fn select_all(&mut self, text: &str) {
        self.anchor = 0;
        self.cursor = text.len();
    }

    /// Select the word (or the run of spaces or punctuation) at `pos`.
    pub fn select_word_at(&mut self, text: &str, pos: usize) {
        let pos = floor(text, pos);
        let kind = |c: char| {
            (
                c.is_alphanumeric() || c == '_' || is_combining_mark(c),
                c == '\n',
            )
        };
        let at = text[pos..]
            .chars()
            .next()
            .or_else(|| text[..pos].chars().next_back());
        let Some(at) = at else {
            return;
        };
        let class = kind(at);
        let start = text[..pos]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| kind(c) == class)
            .last()
            .map_or(pos, |(i, _)| i);
        let end = text[pos..]
            .char_indices()
            .find(|&(_, c)| kind(c) != class)
            .map_or(text.len(), |(i, _)| pos + i);
        self.anchor = start;
        self.cursor = end;
        self.typing = false;
    }

    fn record(&mut self, text: &str, typing: bool) {
        if typing && self.typing {
            return;
        }
        if self.undo.len() == UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(Snapshot {
            text: String::from(text),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        self.redo.clear();
        self.typing = typing;
    }

    /// Replace the selection with `s` (cut to the character limit); `false`
    /// when nothing changed. `typing` joins consecutive typing into one undo
    /// step.
    pub fn insert(&mut self, text: &mut String, s: &str, typing: bool) -> bool {
        let sel = self.selection();
        let room = self.max_chars.map_or(usize::MAX, |max| {
            let kept = text.chars().count() - text[sel.clone()].chars().count();
            max.saturating_sub(kept)
        });
        let cut = s.char_indices().nth(room).map_or(s.len(), |(i, _)| i);
        let s = &s[..cut];
        if s.is_empty() && sel.is_empty() {
            return false;
        }
        self.record(text, typing);
        text.replace_range(sel.clone(), s);
        // A space ends a typed word: the next word is its own undo step.
        self.typing &= !s.ends_with(' ');
        self.cursor = sel.start + s.len();
        self.anchor = self.cursor;
        true
    }

    /// Delete the selection, else the character (or word) before the caret.
    pub fn delete_back(&mut self, text: &mut String, word: bool) -> bool {
        if !self.has_selection() {
            self.anchor = if word {
                prev_word(text, self.cursor)
            } else {
                prev_char(text, self.cursor)
            };
        }
        self.delete_selection(text)
    }

    /// Delete the selection, else the character (or word) after the caret.
    pub fn delete_forward(&mut self, text: &mut String, word: bool) -> bool {
        if !self.has_selection() {
            self.anchor = if word {
                next_word(text, self.cursor)
            } else {
                next_char(text, self.cursor)
            };
        }
        self.delete_selection(text)
    }

    pub fn delete_selection(&mut self, text: &mut String) -> bool {
        let sel = self.selection();
        if sel.is_empty() {
            return false;
        }
        self.record(text, false);
        text.replace_range(sel.clone(), "");
        self.cursor = sel.start;
        self.anchor = sel.start;
        true
    }

    /// Undo the last edit; `false` with nothing to undo.
    pub fn undo(&mut self, text: &mut String) -> bool {
        let Some(before) = self.undo.pop_back() else {
            return false;
        };
        let after = self.swap(text, before);
        self.redo.push(after);
        true
    }

    /// Redo the last undone edit; `false` with nothing to redo.
    pub fn redo(&mut self, text: &mut String) -> bool {
        let Some(after) = self.redo.pop() else {
            return false;
        };
        let before = self.swap(text, after);
        self.undo.push_back(before);
        true
    }

    /// Put `state` in place; returns what was there.
    fn swap(&mut self, text: &mut String, state: Snapshot) -> Snapshot {
        let now = Snapshot {
            text: core::mem::replace(text, state.text),
            cursor: self.cursor,
            anchor: self.anchor,
        };
        (self.cursor, self.anchor) = (state.cursor, state.anchor);
        self.typing = false;
        now
    }
}

/// The last character boundary at or before `pos`, within `text`.
pub(crate) fn floor(text: &str, pos: usize) -> usize {
    let mut pos = pos.min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// After a base character and its combining marks.
fn next_char(text: &str, pos: usize) -> usize {
    text[pos..]
        .char_indices()
        .skip(1)
        .find(|&(_, c)| !is_combining_mark(c))
        .map_or(text.len(), |(i, _)| pos + i)
}

/// Before the base character whose marks end at `pos`.
fn prev_char(text: &str, pos: usize) -> usize {
    text[..pos]
        .char_indices()
        .rev()
        .find(|&(_, c)| !is_combining_mark(c))
        .map_or(0, |(i, _)| i)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_combining_mark(c)
}

fn next_word(text: &str, pos: usize) -> usize {
    let rest = &text[pos..];
    let start = rest.find(is_word).unwrap_or(rest.len());
    rest[start..]
        .find(|c| !is_word(c))
        .map_or(text.len(), |i| pos + start + i)
}

fn prev_word(text: &str, pos: usize) -> usize {
    let head = &text[..pos];
    let end = head.rfind(is_word).unwrap_or(0);
    head[..end]
        .char_indices()
        .rev()
        .find(|&(_, c)| !is_word(c))
        .map_or(0, |(i, c)| i + c.len_utf8())
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
