// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`FocusHandle`]: moving the keyboard focus to a widget from code.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::signal::{Signal, SubscriptionHandle};

/// Lets code give a widget the keyboard focus: pass a clone to the widget
/// (`.focus_handle(&h)`), then call [`focus`](Self::focus). The focus moves at
/// the next tick, if the widget is in the tree and can take it.
///
/// ```
/// use lipos::prelude::*;
///
/// let name = FocusHandle::new();
/// let field = TextEdit::new(Signal::new(String::new())).focus_handle(&name);
/// let edit = Button::new("Edit").on_clicked({
///     let name = name.clone();
///     move || name.focus()
/// });
/// # let _ = (field, edit);
/// ```
#[derive(Clone)]
pub struct FocusHandle {
    requests: Signal<u32>,
    pending: Rc<Cell<bool>>,
}

impl Default for FocusHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusHandle {
    /// A handle no widget holds yet.
    pub fn new() -> Self {
        Self {
            requests: Signal::new(0),
            pending: Rc::new(Cell::new(false)),
        }
    }

    /// Ask for the focus to move to the widget holding this handle.
    pub fn focus(&self) {
        self.pending.set(true);
        self.requests.update(|n| *n = n.wrapping_add(1));
    }

    /// Whether a request is waiting; clears it.
    pub(crate) fn take(&self) -> bool {
        self.pending.replace(false)
    }

    /// Tell the runner about requests from now on.
    pub(crate) fn watch(&self, region: &DirtyRegion) -> Vec<SubscriptionHandle> {
        let region = region.clone();
        alloc::vec![self
            .requests
            .subscribe(move || region.borrow_mut().request_focus())]
    }
}
