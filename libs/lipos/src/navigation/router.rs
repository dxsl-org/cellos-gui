// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Router`]: the pages of a [`StackNavigator`](super::StackNavigator) by
//! key, and its history.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};

use super::Navigator;
use crate::node::Node;

/// Builds one page; given the navigator, for the page's own buttons.
pub(super) type PageBuilder<K> = Rc<dyn Fn(&Navigator<K>) -> Box<dyn Node>>;

/// Page keys mapped to the functions that build their pages, and the
/// history of keys shown.
///
/// `K` is any `Clone + PartialEq` key (`&'static str`, an enum). A page is
/// built anew each time it is shown: on a push, a pop back to it or a
/// replace.
pub struct Router<K: Clone + PartialEq + 'static> {
    routes: Vec<(K, PageBuilder<K>)>,
    history: Vec<K>,
}

impl<K: Clone + PartialEq + 'static> Router<K> {
    /// A router whose history starts at `initial` (register its page too).
    pub fn new(initial: K) -> Self {
        Self {
            routes: Vec::new(),
            history: alloc::vec![initial],
        }
    }

    /// Build `key`'s page with `builder`; it gets the navigator, to clone
    /// into the page's buttons (`nav.push(..)`, `nav.pop()`).
    pub fn register(&mut self, key: K, builder: impl Fn(&Navigator<K>) -> Box<dyn Node> + 'static) {
        self.routes.push((key, Rc::new(builder)));
    }

    /// Whether there is a page to go back to.
    pub fn can_pop(&self) -> bool {
        self.history.len() > 1
    }

    /// The key of the page shown.
    pub fn current_key(&self) -> &K {
        self.history.last().unwrap()
    }

    /// The key a pop goes back to.
    pub(super) fn previous_key(&self) -> Option<&K> {
        self.history.len().checked_sub(2).map(|i| &self.history[i])
    }

    /// `key`'s builder, cloned out: a page builds with the router free, so
    /// it may ask the navigator what it likes.
    pub(super) fn builder(&self, key: &K) -> Option<PageBuilder<K>> {
        self.routes
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, builder)| Rc::clone(builder))
    }

    pub(super) fn push_key(&mut self, key: K) {
        self.history.push(key);
    }

    pub(super) fn pop_key(&mut self) {
        if self.can_pop() {
            self.history.pop();
        }
    }

    pub(super) fn replace_key(&mut self, key: K) {
        if let Some(last) = self.history.last_mut() {
            *last = key;
        }
    }
}
