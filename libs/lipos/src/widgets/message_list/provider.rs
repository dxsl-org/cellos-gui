// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a [`MessageList`](super::MessageList) shows (a [`KeyedProvider`]) and
//! how an app steers it ([`MessageListHandle`]).

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::dirty::DirtyRegion;
use crate::model::{Model, ModelNotify};
use crate::node::Node;
use crate::signal::Signal;

/// Rows of a [`MessageList`](super::MessageList), each with a stable key.
pub trait KeyedProvider: 'static {
    /// Number of rows.
    fn len(&self) -> usize;

    /// Whether there are no rows.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The key of row `index`: stable while the row exists, unique.
    fn key(&self, index: usize) -> u64;

    /// A widget for row `index`, built when it scrolls into view.
    fn build(&self, index: usize) -> Box<dyn Node>;

    /// A guess at row `index`'s height until it is laid out.
    fn estimate(&self, _index: usize) -> f32 {
        48.0
    }

    /// Where row inserts, removals and resets are announced; `None` for rows
    /// that never change.
    fn notify(&self) -> Option<&ModelNotify> {
        None
    }
}

/// Reads a row's key from its data.
type KeyOf<D> = Box<dyn Fn(&D) -> u64>;
/// Builds a row's widget from its data.
type BuildFrom<D> = Box<dyn Fn(&D) -> Box<dyn Node>>;

/// A [`Model`]'s rows as keyed rows: `key` and `build` read a row's data.
pub struct ModelRows<M: Model> {
    model: Rc<M>,
    key: KeyOf<M::Data>,
    build: BuildFrom<M::Data>,
}

impl<M: Model> ModelRows<M> {
    /// Rows of `model`, keyed by `key`, each shown by what `build` makes.
    pub fn new(
        model: Rc<M>,
        key: impl Fn(&M::Data) -> u64 + 'static,
        build: impl Fn(&M::Data) -> Box<dyn Node> + 'static,
    ) -> Self {
        Self {
            model,
            key: Box::new(key),
            build: Box::new(build),
        }
    }
}

impl<M: Model> KeyedProvider for ModelRows<M> {
    fn len(&self) -> usize {
        self.model.row_count()
    }

    fn key(&self, index: usize) -> u64 {
        self.model
            .row_data(index)
            .map_or(index as u64, |d| (self.key)(&d))
    }

    fn build(&self, index: usize) -> Box<dyn Node> {
        match self.model.row_data(index) {
            Some(d) => (self.build)(&d),
            None => Box::new(crate::widgets::FlexBox::column()),
        }
    }

    fn notify(&self) -> Option<&ModelNotify> {
        Some(self.model.notify())
    }
}

/// Where a row lands when scrolled to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollAlign {
    /// Its top at the list's top.
    Start,
    /// Its middle at the list's middle.
    Center,
    /// Its bottom at the list's bottom.
    End,
}

/// What a handle asked for, served at the next layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    ToKey(u64, ScrollAlign),
    ToBottom,
    Invalidate(u64),
}

/// State a list shares with its handles.
#[derive(Default)]
pub(crate) struct Shared {
    pub commands: Vec<Command>,
    /// Set once the list subscribed: asks for its in-place layout.
    pub region: Option<(DirtyRegion, crate::layout::Rect)>,
}

/// Steers a [`MessageList`](super::MessageList) from app code.
#[derive(Clone)]
pub struct MessageListHandle {
    pub(crate) shared: Rc<RefCell<Shared>>,
    pub(crate) at_bottom: Signal<bool>,
}

impl MessageListHandle {
    fn push(&self, command: Command) {
        let mut shared = self.shared.borrow_mut();
        shared.commands.push(command);
        if let Some((region, bounds)) = &shared.region {
            let mut region = region.borrow_mut();
            region.mark(*bounds);
            region.request_layout_in_place();
        }
    }

    /// Scroll so the row with `key` sits as `align` says (nothing if no row
    /// has it). Stops following the bottom unless that is where it lands.
    pub fn scroll_to_key(&self, key: u64, align: ScrollAlign) {
        self.push(Command::ToKey(key, align));
    }

    /// Scroll to the end and follow it as rows grow or arrive.
    pub fn scroll_to_bottom(&self) {
        self.push(Command::ToBottom);
    }

    /// Lay the row with `key` out again (its content changed size without
    /// a signal the row widget follows).
    pub fn invalidate(&self, key: u64) {
        self.push(Command::Invalidate(key));
    }

    /// `true` while the list shows its end (and follows it).
    pub fn is_at_bottom(&self) -> Signal<bool> {
        self.at_bottom.clone()
    }
}
