// SPDX-License-Identifier: MIT OR Apache-2.0
//! Overlay layer: what widgets ask `App` to show above the tree.
//!
//! A widget cannot reach `App` while it handles an event (the app is
//! borrowed), so `EventCx::push_modal`/`push_popup`/`pop_overlay`/`show_toast`
//! queue an [`OverlayAction`]. `App` applies the queue after the event
//! pass, and again before the next one.

extern crate alloc;
use alloc::rc::Rc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::RefCell;

use crate::node::Node;
use crate::widgets::toast::ToastConfig;

/// One overlay on the layer stack.
pub(crate) struct OverlayEntry {
    pub(crate) widget: Box<dyn Node>,
    /// Modal: nothing below receives input, and it holds the focus.
    pub(crate) blocking: bool,
    /// A press outside `widget.bounds()` closes it.
    pub(crate) dismiss_outside: bool,
}

impl OverlayEntry {
    pub(crate) fn modal(widget: Box<dyn Node>) -> Self {
        Self {
            widget,
            blocking: true,
            dismiss_outside: false,
        }
    }

    pub(crate) fn popup(widget: Box<dyn Node>) -> Self {
        Self {
            widget,
            blocking: false,
            dismiss_outside: true,
        }
    }
}

/// A change to the overlay layer, applied by `App` after the event pass.
pub(crate) enum OverlayAction {
    Push(OverlayEntry),
    Pop,
    ShowToast(ToastConfig),
}

/// Actions queued during one event pass.
pub(crate) type ActionQueue = Rc<RefCell<Vec<OverlayAction>>>;
