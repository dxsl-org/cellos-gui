// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Navigator`]: the handle that moves a
//! [`StackNavigator`](super::StackNavigator) between pages, and the clock
//! of its slide.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use super::router::{PageBuilder, Router};
use super::stack_nav::SlideDir;
use crate::dirty::Clock;
use crate::node::Node;
use crate::signal::{Computed, Signal};

/// How long a page takes to slide in.
pub(super) const SLIDE_MS: u32 = 200;

/// A page a navigation built, and the slide that brings it in (`None`: at
/// once).
pub(super) type Built = (Box<dyn Node>, Option<SlideDir>);

/// What a [`Navigator`] and its [`StackNavigator`](super::StackNavigator)
/// share. Pages a navigation built wait in `pending` until the navigator's
/// next layout puts the last one on screen.
pub(super) struct Shared<K: Clone + PartialEq + 'static> {
    pub(super) router: RefCell<Router<K>>,
    pub(super) pending: RefCell<Vec<Built>>,
    /// The shown page's key; set on every navigation, which also asks the
    /// navigator to lay out again.
    pub(super) current: Signal<K>,
    /// Counts navigations: a page whose build saw another navigation start
    /// (its builder redirected) is dropped for that one's page.
    pub(super) generation: Cell<u64>,
    /// The navigator is still alive: once it is gone, built pages are
    /// dropped instead of waiting for a layout that never comes.
    pub(super) shown: Cell<bool>,
}

/// Moves a [`StackNavigator`](super::StackNavigator) between its pages:
/// clone it into the buttons and callbacks of the pages. Each call changes
/// the history, then builds the new page (its builder already sees the new
/// history and key); the navigator shows it at its next layout, sliding
/// unless the system asks for reduced motion.
pub struct Navigator<K: Clone + PartialEq + 'static>(pub(super) Rc<Shared<K>>);

impl<K: Clone + PartialEq + 'static> Clone for Navigator<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K: Clone + PartialEq + 'static> Navigator<K> {
    /// Go forward to `key`'s page (it slides in from the right). `false`
    /// if no page is registered for `key`.
    pub fn push(&self, key: K) -> bool {
        let Some(builder) = self.0.router.borrow().builder(&key) else {
            return false;
        };
        self.0.router.borrow_mut().push_key(key);
        self.show(&builder, Some(SlideDir::Forward))
    }

    /// Go back to the previous page (it slides in from the left). `false`
    /// at the first page.
    pub fn pop(&self) -> bool {
        let builder = {
            let router = self.0.router.borrow();
            router.previous_key().and_then(|key| router.builder(key))
        };
        let Some(builder) = builder else {
            return false;
        };
        self.0.router.borrow_mut().pop_key();
        self.show(&builder, Some(SlideDir::Backward))
    }

    /// Show `key`'s page in place of the current one, without a slide and
    /// without a step in the history. `false` if `key` has no page.
    pub fn replace(&self, key: K) -> bool {
        let Some(builder) = self.0.router.borrow().builder(&key) else {
            return false;
        };
        self.0.router.borrow_mut().replace_key(key);
        self.show(&builder, None)
    }

    /// Whether [`pop`](Self::pop) has a page to go back to.
    pub fn can_pop(&self) -> bool {
        self.0.router.borrow().can_pop()
    }

    /// The shown page's key, following every navigation.
    pub fn current(&self) -> Computed<K> {
        self.0.current.map(K::clone)
    }

    /// The history already moved: note the key, then build the page with
    /// the router free (the builder may ask the navigator anything, or
    /// navigate again, whose page then wins).
    fn show(&self, builder: &PageBuilder<K>, slide: Option<SlideDir>) -> bool {
        let generation = self.0.generation.get().wrapping_add(1);
        self.0.generation.set(generation);
        let key = self.0.router.borrow().current_key().clone();
        self.0.current.set(key);
        let page = builder(self);
        if self.0.shown.get() && self.0.generation.get() == generation {
            self.0.pending.borrow_mut().push((page, slide));
        }
        true
    }

    /// The current key's page, for the navigator's first one.
    pub(super) fn build_current(&self) -> Option<Box<dyn Node>> {
        let builder = {
            let router = self.0.router.borrow();
            router.builder(router.current_key())
        }?;
        Some(builder(self))
    }
}

/// The slide's progress, advanced by the app's frames while it runs.
pub(super) struct Slide {
    pub(super) elapsed: Cell<u32>,
    pub(super) running: Cell<bool>,
    /// Bumped on every advance: the navigator repaints when it changes.
    pub(super) frame: Signal<u32>,
}

impl Slide {
    pub(super) fn start(&self) {
        self.elapsed.set(0);
        self.running.set(true);
    }

    /// 0 at the start to 1 when done.
    pub(super) fn t(&self) -> f32 {
        if self.running.get() {
            self.elapsed.get() as f32 / SLIDE_MS as f32
        } else {
            1.0
        }
    }
}

impl Clock for Slide {
    fn advance(&self, dt_ms: u32) {
        if !self.running.get() {
            return;
        }
        let elapsed = self.elapsed.get().saturating_add(dt_ms);
        self.elapsed.set(elapsed.min(SLIDE_MS));
        self.running.set(elapsed < SLIDE_MS);
        self.frame.update(|f| *f = f.wrapping_add(1));
    }

    fn next_deadline(&self) -> Option<u32> {
        self.running.get().then_some(0)
    }
}
