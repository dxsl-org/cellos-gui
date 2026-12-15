// SPDX-License-Identifier: MIT OR Apache-2.0
//! `MarkdownSource`: a shared, appendable Markdown document.

extern crate alloc;
use alloc::{rc::Rc, string::String};
use core::cell::{Ref, RefCell};

use super::parse::{Block, IncrementalDoc};
use crate::signal::{Signal, SubscriptionHandle};

/// A Markdown document shared between the app and [`Markdown`] widgets
/// (`Markdown::from_source`). Clones share one document.
///
/// [`append`](Self::append) adds streamed text without copying what is
/// already there, and the next parse re-parses only the open tail (see
/// [`IncrementalDoc`]). Changes are parsed lazily, once per read, so a burst
/// of appends between frames costs one parse.
///
/// [`Markdown`]: crate::widgets::Markdown
#[derive(Clone)]
pub struct MarkdownSource {
    doc: Rc<RefCell<IncrementalDoc>>,
    version: Signal<u64>,
}

impl MarkdownSource {
    /// A document holding `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            doc: Rc::new(RefCell::new(IncrementalDoc::new(text))),
            version: Signal::new(0),
        }
    }

    /// Append `text` (a streamed token) and notify subscribers.
    pub fn append(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.doc.borrow_mut().append(text);
        self.bump();
    }

    /// Replace the text and notify subscribers if it changed. Blocks before
    /// the changed part are kept when the old text is a prefix up to the
    /// last open block.
    pub fn set(&self, text: &str) {
        if self.doc.borrow_mut().set(text) {
            self.bump();
        }
    }

    /// The current text. Do not hold it across `append` or `set`.
    pub fn text(&self) -> Ref<'_, str> {
        Ref::map(self.doc.borrow(), IncrementalDoc::source)
    }

    /// Counts changes: each `append` or changing `set` adds one.
    pub fn version(&self) -> u64 {
        *self.version.get()
    }

    /// Run `f` after every change; the subscription lasts as long as the
    /// returned handle.
    pub fn subscribe(&self, f: impl Fn() + 'static) -> SubscriptionHandle {
        self.version.subscribe(f)
    }

    /// The parsed blocks, brought up to date. Do not hold them across
    /// `append` or `set`.
    pub fn blocks(&self) -> Ref<'_, [Block]> {
        self.doc.borrow_mut().update();
        Ref::map(self.doc.borrow(), IncrementalDoc::blocks)
    }

    /// Index of the first top-level block the latest parse changed (a block
    /// citing a footnote whose definition came or went counts); the blocks
    /// before it are as they were. A reader that saw every parse re-renders
    /// from here.
    pub fn first_changed_block(&self) -> usize {
        let mut doc = self.doc.borrow_mut();
        doc.update();
        let first = doc.refreshed().first().copied();
        first.map_or(doc.changed().start, |i| i.min(doc.changed().start))
    }

    pub(crate) fn doc(&self) -> &Rc<RefCell<IncrementalDoc>> {
        &self.doc
    }

    fn bump(&self) {
        let next = self.version.value().wrapping_add(1);
        self.version.set(next);
    }
}

impl Default for MarkdownSource {
    fn default() -> Self {
        Self::new(String::new())
    }
}
