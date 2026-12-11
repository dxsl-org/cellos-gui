// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rows of a model kept in step with it: one widget per row, each built from
//! the row's own signals (`Signal<T>` for its data, `Signal<i32>` for its
//! position). A changed row only sets its signal, so only its widgets
//! repaint; inserted and removed rows are added or dropped at the next layout
//! without rebuilding the others.
//!
//! Several structural changes between two layouts rebuild every row: the
//! events no longer say which data each new row had, the model only has the
//! final rows.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::dirty::DirtyRegion;
use crate::model::{ModelEvent, ModelRc, RowBuilder};
use crate::node::Node;
use crate::signal::{Signal, SubscriptionHandle};

/// A change of one run of rows, relative to its first row.
pub(crate) enum Splice {
    Insert(usize, Vec<Box<dyn Node>>),
    Remove(usize, usize),
    Replace(Vec<Box<dyn Node>>),
}

/// The rows of one model, independent of the row type.
pub(crate) trait RowSource {
    /// Every row, built now.
    fn build_all(&mut self) -> Vec<Box<dyn Node>>;
    /// The changes since the last call, as splices of the row widgets.
    fn take_splices(&mut self) -> Vec<Splice>;
    /// Where structural changes ask for a layout.
    fn watch(&mut self, region: DirtyRegion);
}

/// The signals of one built row.
struct Row<T: 'static> {
    data: Signal<T>,
    index: Signal<i32>,
}

struct State<T: 'static> {
    rows: Vec<Row<T>>,
    /// Structural changes not applied yet.
    pending: Vec<ModelEvent>,
    region: Option<DirtyRegion>,
    /// The subscription on the current model's notifications.
    on_model: Option<SubscriptionHandle>,
}

pub(crate) struct Rows<T: Clone + 'static> {
    models: Signal<ModelRc<T>>,
    build: RowBuilder<T>,
    state: Rc<RefCell<State<T>>>,
    /// The subscription noticing a replaced model.
    _on_replace: SubscriptionHandle,
}

impl<T: Clone + 'static> Rows<T> {
    pub(crate) fn new(models: &Signal<ModelRc<T>>, build: RowBuilder<T>) -> Self {
        let state = Rc::new(RefCell::new(State {
            rows: Vec::new(),
            pending: Vec::new(),
            region: None,
            on_model: None,
        }));
        attach(&state, models);
        let on_replace = {
            let (weak, models_weak) = (Rc::downgrade(&state), models.downgrade());
            models.subscribe(move || {
                let (Some(state), Some(models)) = (weak.upgrade(), models_weak.upgrade()) else {
                    return;
                };
                attach(&state, &models);
                queue(&state, ModelEvent::Reset);
            })
        };
        Self {
            models: models.clone(),
            build,
            state,
            _on_replace: on_replace,
        }
    }

    /// The widget of row `i` with fresh signals, recorded at `at`.
    fn build_row(&self, rows: &mut Vec<Row<T>>, at: usize, data: T) -> Box<dyn Node> {
        let row = Row {
            data: Signal::new(data),
            index: Signal::new(at as i32),
        };
        let node = (self.build)(row.data.clone(), row.index.clone());
        rows.insert(at, row);
        node
    }
}

/// Subscribe `state` to the notifications of the model `models` holds now.
fn attach<T: Clone + 'static>(state: &Rc<RefCell<State<T>>>, models: &Signal<ModelRc<T>>) {
    let (weak, models_weak) = (Rc::downgrade(state), models.downgrade());
    let handle = models.get().model().notify().subscribe(move |event| {
        let (Some(state), Some(models)) = (weak.upgrade(), models_weak.upgrade()) else {
            return;
        };
        match *event {
            // A changed row with nothing queued before it: set its signal now,
            // so only its widgets repaint.
            ModelEvent::Changed(i) if state.borrow().pending.is_empty() => {
                let data = models.get().get(i);
                let signal = state.borrow().rows.get(i).map(|r| r.data.clone());
                if let (Some(signal), Some(data)) = (signal, data) {
                    signal.set(data);
                }
            }
            other => queue(&state, other),
        }
    });
    state.borrow_mut().on_model = Some(handle);
}

/// Queue a change and ask for a layout to apply it.
fn queue<T>(state: &Rc<RefCell<State<T>>>, event: ModelEvent) {
    let region = {
        let mut s = state.borrow_mut();
        s.pending.push(event);
        s.region.clone()
    };
    if let Some(region) = region {
        region.borrow_mut().request_layout();
    }
}

impl<T: Clone + 'static> RowSource for Rows<T> {
    fn build_all(&mut self) -> Vec<Box<dyn Node>> {
        let model = self.models.get().clone();
        let mut rows = Vec::new();
        let nodes = (0..model.len())
            .filter_map(|i| model.get(i))
            .enumerate()
            .map(|(i, data)| self.build_row(&mut rows, i, data))
            .collect();
        let mut state = self.state.borrow_mut();
        state.rows = rows;
        state.pending.clear();
        nodes
    }

    fn take_splices(&mut self) -> Vec<Splice> {
        let pending = core::mem::take(&mut self.state.borrow_mut().pending);
        let structural = pending
            .iter()
            .filter(|e| !matches!(e, ModelEvent::Changed(_)))
            .count();
        if structural > 1 || pending.contains(&ModelEvent::Reset) {
            return alloc::vec![Splice::Replace(self.build_all())];
        }
        let model = self.models.get().clone();
        let mut splices = Vec::new();
        let mut rows = core::mem::take(&mut self.state.borrow_mut().rows);
        for event in pending {
            match event {
                ModelEvent::Inserted(at, count) => {
                    let at = at.min(rows.len());
                    let nodes = (at..at + count)
                        .filter_map(|i| model.get(i).map(|data| (i, data)))
                        .map(|(i, data)| self.build_row(&mut rows, i, data))
                        .collect();
                    splices.push(Splice::Insert(at, nodes));
                }
                ModelEvent::Removed(at, count) => {
                    let end = (at + count).min(rows.len());
                    let at = at.min(end);
                    rows.drain(at..end);
                    splices.push(Splice::Remove(at, end - at));
                }
                ModelEvent::Changed(i) => {
                    if let (Some(row), Some(data)) = (rows.get(i), model.get(i)) {
                        row.data.set(data);
                    }
                }
                ModelEvent::Reset => {}
            }
        }
        for (i, row) in rows.iter().enumerate() {
            let i = i as i32;
            if *row.index.get() != i {
                row.index.set(i);
            }
        }
        self.state.borrow_mut().rows = rows;
        splices
    }

    fn watch(&mut self, region: DirtyRegion) {
        self.state.borrow_mut().region = Some(region);
    }
}

#[cfg(test)]
#[path = "repeat_tests.rs"]
mod tests;
