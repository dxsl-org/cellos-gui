// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lists that change while shown: a [`Model`] holds rows and tells its views
//! what changed ([`ModelNotify`]); [`VecModel`] is the editable one;
//! [`ModelRc`] is the shared handle properties and views hold.
//!
//! ```rust
//! use lipos::prelude::*;
//!
//! let names: ModelRc<String> = ModelRc::from(vec![String::from("Ann")]);
//! let column = FlexBox::column()
//!     .hug()
//!     .repeat(&Signal::new(names.clone()), |name, _row| Text::new(&name));
//! names.push(String::from("Bob")); // the column gains a row; Ann's is kept
//! # let _ = column;
//! ```

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::signal::{Signal, SubscriptionHandle};

#[path = "model_rc.rs"]
mod rc;
pub use rc::ModelRc;

/// What a model calls when its rows change.
type Listener = Rc<dyn Fn(&ModelEvent)>;

/// What changed in a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelEvent {
    /// The data of row `0` changed.
    Changed(usize),
    /// `.1` rows were inserted at row `.0`.
    Inserted(usize, usize),
    /// `.1` rows were removed from row `.0`.
    Removed(usize, usize),
    /// Anything may have changed.
    Reset,
}

/// A list of rows a UI shows.
///
/// An implementation calls its [`ModelNotify`] after every change. Editing is
/// optional: a read-only model keeps the default methods, which change
/// nothing and return `false`.
pub trait Model: 'static {
    /// One row.
    type Data: Clone + 'static;
    /// How many rows there are.
    fn row_count(&self) -> usize;
    /// Row `row`, or `None` past the end.
    fn row_data(&self, row: usize) -> Option<Self::Data>;
    /// Where the model reports its changes.
    fn notify(&self) -> &ModelNotify;
    /// Replace row `row`; `false` if the model is read-only or `row` is out of range.
    fn set_row_data(&self, _row: usize, _data: Self::Data) -> bool {
        false
    }
    /// Insert a row before `row` (`row_count()` appends); `false` if read-only or out of range.
    fn insert_row(&self, _row: usize, _data: Self::Data) -> bool {
        false
    }
    /// Remove row `row`; `false` if read-only or out of range.
    fn remove_row(&self, _row: usize) -> bool {
        false
    }
    /// Remove every row; `false` if read-only.
    fn clear(&self) -> bool {
        false
    }
}

/// The change notifications of one model, and its row count as a signal.
pub struct ModelNotify {
    count: Signal<usize>,
    subscribers: RefCell<Vec<Listener>>,
}

impl ModelNotify {
    /// Notifications for a model of `rows` rows.
    pub fn new(rows: usize) -> Self {
        Self {
            count: Signal::new(rows),
            subscribers: RefCell::new(Vec::new()),
        }
    }

    /// Row `row` changed.
    pub fn row_changed(&self, row: usize) {
        self.send(ModelEvent::Changed(row));
    }

    /// `count` rows were inserted at `row`.
    pub fn rows_inserted(&self, row: usize, count: usize) {
        self.count.update(|n| *n += count);
        self.send(ModelEvent::Inserted(row, count));
    }

    /// `count` rows were removed from `row`.
    pub fn rows_removed(&self, row: usize, count: usize) {
        self.count.update(|n| *n = n.saturating_sub(count));
        self.send(ModelEvent::Removed(row, count));
    }

    /// Anything changed; the model now has `rows` rows.
    pub fn reset(&self, rows: usize) {
        self.count.set(rows);
        self.send(ModelEvent::Reset);
    }

    /// The row count, as a signal that follows inserts and removes.
    pub fn count(&self) -> Signal<usize> {
        self.count.clone()
    }

    /// Call `f` with every change while the returned handle lives.
    pub fn subscribe(&self, f: impl Fn(&ModelEvent) + 'static) -> SubscriptionHandle {
        let f: Listener = Rc::new(f);
        let mut subs = self.subscribers.borrow_mut();
        subs.retain(|s| Rc::strong_count(s) > 1);
        subs.push(Rc::clone(&f));
        SubscriptionHandle::holding(f)
    }

    fn send(&self, event: ModelEvent) {
        // A copy, so a subscriber may subscribe or drop handles while called.
        let subs: Vec<Listener> = self
            .subscribers
            .borrow()
            .iter()
            .filter(|s| Rc::strong_count(s) > 1)
            .cloned()
            .collect();
        for s in subs {
            s(&event);
        }
    }
}

/// An editable model over a `Vec`.
pub struct VecModel<T> {
    rows: RefCell<Vec<T>>,
    notify: ModelNotify,
}

impl<T: Clone + 'static> VecModel<T> {
    /// An empty model.
    pub fn new() -> Self {
        Self::from(Vec::new())
    }

    /// How many rows there are.
    pub fn len(&self) -> usize {
        self.rows.borrow().len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Append a row.
    pub fn push(&self, row: T) {
        let at = self.len();
        self.insert_row(at, row);
    }

    /// Replace every row.
    pub fn set_vec(&self, rows: Vec<T>) {
        let count = rows.len();
        *self.rows.borrow_mut() = rows;
        self.notify.reset(count);
    }
}

impl<T: Clone + 'static> Default for VecModel<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + 'static> From<Vec<T>> for VecModel<T> {
    fn from(rows: Vec<T>) -> Self {
        Self {
            notify: ModelNotify::new(rows.len()),
            rows: RefCell::new(rows),
        }
    }
}

impl<T: Clone + 'static> Model for VecModel<T> {
    type Data = T;

    fn row_count(&self) -> usize {
        self.len()
    }

    fn row_data(&self, row: usize) -> Option<T> {
        self.rows.borrow().get(row).cloned()
    }

    fn notify(&self) -> &ModelNotify {
        &self.notify
    }

    fn set_row_data(&self, row: usize, data: T) -> bool {
        {
            let mut rows = self.rows.borrow_mut();
            let Some(slot) = rows.get_mut(row) else {
                return false;
            };
            *slot = data;
        }
        self.notify.row_changed(row);
        true
    }

    fn insert_row(&self, row: usize, data: T) -> bool {
        {
            let mut rows = self.rows.borrow_mut();
            if row > rows.len() {
                return false;
            }
            rows.insert(row, data);
        }
        self.notify.rows_inserted(row, 1);
        true
    }

    fn remove_row(&self, row: usize) -> bool {
        {
            let mut rows = self.rows.borrow_mut();
            if row >= rows.len() {
                return false;
            }
            rows.remove(row);
        }
        self.notify.rows_removed(row, 1);
        true
    }

    fn clear(&self) -> bool {
        let count = core::mem::take(&mut *self.rows.borrow_mut()).len();
        if count > 0 {
            self.notify.rows_removed(0, count);
        }
        true
    }
}

/// `Box<dyn Fn>` building a row's widget from its signals.
pub(crate) type RowBuilder<T> = Box<dyn Fn(Signal<T>, Signal<i32>) -> Box<dyn crate::node::Node>>;

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
