// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`ListView::rows`]: a virtualised list whose rows are built from a model,
//! only for the rows in view. A changed row sets the signals of its built
//! widget, if it is built; inserted, removed and replaced rows rebuild the
//! rows in view at the next layout.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use super::list_view::{ListDataProvider, ListView, VirtualListView};
use crate::dirty::DirtyRegion;
use crate::model::{ModelEvent, ModelRc, RowBuilder};
use crate::node::{IntoNode, Node};
use crate::signal::{Signal, SubscriptionHandle, WeakSignal};

impl ListView {
    /// A virtualised list of the rows of the model `models` holds, each built
    /// by `row(data, index)` when it comes into view.
    ///
    /// Rows share one height: [`VirtualListView::item_height`], or the height
    /// the first row asks for.
    pub fn rows<T: Clone + 'static, N: IntoNode>(
        models: &Signal<ModelRc<T>>,
        row: impl Fn(Signal<T>, Signal<i32>) -> N + 'static,
    ) -> VirtualListView {
        VirtualListView::new(ModelRows::new(
            models,
            alloc::boxed::Box::new(move |data, index| row(data, index).into_node()),
        ))
    }
}

struct Watch {
    /// Rows changed in number or order: rebuild those in view.
    reset: bool,
    region: Option<DirtyRegion>,
    on_model: Option<SubscriptionHandle>,
}

/// A built row's data signal, by model row.
type Live<T> = Rc<RefCell<Vec<(usize, WeakSignal<T>)>>>;

struct ModelRows<T: Clone + 'static> {
    models: Signal<ModelRc<T>>,
    build: RowBuilder<T>,
    /// Row height; `0.0` until set or measured.
    height: Cell<f32>,
    live: Live<T>,
    watch: Rc<RefCell<Watch>>,
    _on_replace: SubscriptionHandle,
}

impl<T: Clone + 'static> ModelRows<T> {
    fn new(models: &Signal<ModelRc<T>>, build: RowBuilder<T>) -> Self {
        let live: Live<T> = Rc::new(RefCell::new(Vec::new()));
        let watch = Rc::new(RefCell::new(Watch {
            reset: false,
            region: None,
            on_model: None,
        }));
        attach(&watch, &live, models);
        let on_replace = {
            let (watch_weak, live) = (Rc::downgrade(&watch), Rc::clone(&live));
            let models_weak = models.downgrade();
            models.subscribe(move || {
                let (Some(watch), Some(models)) = (watch_weak.upgrade(), models_weak.upgrade())
                else {
                    return;
                };
                attach(&watch, &live, &models);
                restructure(&watch);
            })
        };
        Self {
            models: models.clone(),
            build,
            height: Cell::new(0.0),
            live,
            watch,
            _on_replace: on_replace,
        }
    }
}

fn attach<T: Clone + 'static>(
    watch: &Rc<RefCell<Watch>>,
    live: &Live<T>,
    models: &Signal<ModelRc<T>>,
) {
    let (watch_weak, live) = (Rc::downgrade(watch), Rc::clone(live));
    let models_weak = models.downgrade();
    let handle = models.get().model().notify().subscribe(move |event| {
        let (Some(watch), Some(models)) = (watch_weak.upgrade(), models_weak.upgrade()) else {
            return;
        };
        match *event {
            ModelEvent::Changed(i) => {
                let Some(data) = models.get().get(i) else {
                    return;
                };
                let built: Vec<Signal<T>> = live
                    .borrow()
                    .iter()
                    .filter(|(row, _)| *row == i)
                    .filter_map(|(_, s)| s.upgrade())
                    .collect();
                for signal in built {
                    signal.set(data.clone());
                }
            }
            _ => restructure(&watch),
        }
    });
    watch.borrow_mut().on_model = Some(handle);
}

fn restructure(watch: &Rc<RefCell<Watch>>) {
    let region = {
        let mut w = watch.borrow_mut();
        w.reset = true;
        w.region.clone()
    };
    if let Some(region) = region {
        region.borrow_mut().request_layout();
    }
}

impl<T: Clone + 'static> ListDataProvider for ModelRows<T> {
    fn item_count(&self) -> usize {
        self.models.get().len()
    }

    fn item_height(&self) -> f32 {
        self.height.get()
    }

    fn build_item(&self, index: usize) -> alloc::boxed::Box<dyn Node> {
        let data = self
            .models
            .get()
            .get(index)
            .unwrap_or_else(|| unreachable!("build_item is called for rows below item_count"));
        let signal = Signal::new(data);
        let mut live = self.live.borrow_mut();
        live.retain(|(_, s)| s.upgrade().is_some());
        live.push((index, signal.downgrade()));
        drop(live);
        (self.build)(signal, Signal::new(index as i32))
    }

    fn set_item_height(&self, height: f32) {
        self.height.set(height);
    }

    fn take_reset(&self) -> bool {
        core::mem::replace(&mut self.watch.borrow_mut().reset, false)
    }

    fn watch(&self, region: DirtyRegion) {
        self.watch.borrow_mut().region = Some(region);
    }
}
