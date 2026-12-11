// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`ModelRc`]: the shared handle list properties and views hold.

use alloc::{rc::Rc, vec::Vec};
use core::cell::RefCell;

use super::{Model, VecModel};
use crate::signal::{Signal, SubscriptionHandle};

/// A shared handle to any model; what list properties and views hold.
///
/// Its editing methods forward to the model. On a read-only model they do
/// nothing (debug builds panic: an edit that cannot happen is a bug).
/// Two handles are equal when they share one model.
pub struct ModelRc<T: 'static> {
    model: Rc<dyn Model<Data = T>>,
}

impl<T: 'static> Clone for ModelRc<T> {
    fn clone(&self) -> Self {
        Self {
            model: Rc::clone(&self.model),
        }
    }
}

impl<T: 'static> PartialEq for ModelRc<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.model, &other.model)
    }
}

impl<T: Clone + 'static> Default for ModelRc<T> {
    fn default() -> Self {
        Self::new(VecModel::new())
    }
}

impl<T: Clone + 'static> From<Vec<T>> for ModelRc<T> {
    fn from(rows: Vec<T>) -> Self {
        Self::new(VecModel::from(rows))
    }
}

impl<T: Clone + 'static> From<VecModel<T>> for ModelRc<T> {
    fn from(model: VecModel<T>) -> Self {
        Self::new(model)
    }
}

impl<T: Clone + 'static> ModelRc<T> {
    /// A handle to `model`.
    pub fn new(model: impl Model<Data = T>) -> Self {
        Self {
            model: Rc::new(model),
        }
    }

    /// The model itself.
    pub fn model(&self) -> &dyn Model<Data = T> {
        &*self.model
    }

    /// How many rows there are.
    pub fn len(&self) -> usize {
        self.model.row_count()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Row `row`, or `None` past the end.
    pub fn get(&self, row: usize) -> Option<T> {
        self.model.row_data(row)
    }

    /// Row `row` for generated `xs[i]` reads: past the end, debug builds panic
    /// and release builds give `T::default()`.
    pub fn row(&self, row: usize) -> T
    where
        T: Default,
    {
        let found = self.get(row);
        debug_assert!(found.is_some(), "row {row} is past the end of the list");
        found.unwrap_or_default()
    }

    /// The row count as a signal; it follows inserts and removes.
    pub fn count(&self) -> Signal<usize> {
        self.model.notify().count()
    }

    /// Replace row `row`.
    pub fn set(&self, row: usize, data: T) {
        let done = self.model.set_row_data(row, data);
        debug_assert!(done || row >= self.len(), "the model is read-only");
    }

    /// Append a row.
    pub fn push(&self, data: T) {
        self.insert(self.len(), data);
    }

    /// Insert a row before `row`.
    pub fn insert(&self, row: usize, data: T) {
        let done = self.model.insert_row(row, data);
        debug_assert!(done || row > self.len(), "the model is read-only");
    }

    /// Remove row `row`.
    pub fn remove(&self, row: usize) {
        let done = self.model.remove_row(row);
        debug_assert!(done || row >= self.len(), "the model is read-only");
    }

    /// Remove every row.
    pub fn clear(&self) {
        let done = self.model.clear();
        debug_assert!(done, "the model is read-only");
    }

    /// The row count of whatever model `models` holds, following both its
    /// edits and a replaced model.
    pub fn length_of(models: &Signal<ModelRc<T>>) -> Signal<usize> {
        let out = Signal::new(models.get().len());
        let current: Rc<RefCell<Option<SubscriptionHandle>>> = Rc::new(RefCell::new(None));
        let follow = {
            let (out, current) = (out.downgrade(), Rc::clone(&current));
            move |model: &ModelRc<T>| {
                let Some(out_now) = out.upgrade() else { return };
                out_now.set(model.len());
                let count = model.count();
                let weak = out.clone();
                let watched = count.clone();
                let handle = count.subscribe(move || {
                    if let Some(out) = weak.upgrade() {
                        let n = *watched.get();
                        out.set(n);
                    }
                });
                *current.borrow_mut() = Some(handle);
            }
        };
        follow(&models.get());
        let source = models.downgrade();
        let follow = Rc::new(follow);
        let on_replace = models.subscribe(move || {
            if let Some(models) = source.upgrade() {
                let model = models.get().clone();
                follow(&model);
            }
        });
        out.keep(on_replace);
        out
    }

    /// A counter that changes on every edit of whatever model `models` holds
    /// (rows set, added, removed) and when the model is replaced: give it to
    /// what must repaint when any row changes (`Drawing::redraw`).
    pub fn revision_of(models: &Signal<ModelRc<T>>) -> Signal<u64> {
        let out = Signal::new(0u64);
        let current: Rc<RefCell<Option<SubscriptionHandle>>> = Rc::new(RefCell::new(None));
        let follow = {
            let (out, current) = (out.downgrade(), Rc::clone(&current));
            move |model: &ModelRc<T>| {
                let weak = out.clone();
                let handle = model.model().notify().subscribe(move |_| {
                    if let Some(out) = weak.upgrade() {
                        out.update(|n| *n += 1);
                    }
                });
                *current.borrow_mut() = Some(handle);
            }
        };
        follow(&models.get());
        let source = models.downgrade();
        let bump = out.downgrade();
        let on_replace = models.subscribe(move || {
            if let Some(models) = source.upgrade() {
                let model = models.get().clone();
                follow(&model);
            }
            if let Some(out) = bump.upgrade() {
                out.update(|n| *n += 1);
            }
        });
        out.keep(on_replace);
        out
    }
}
