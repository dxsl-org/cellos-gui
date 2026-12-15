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
use crate::widgets::toast::{ToastConfig, ToastId};

/// One overlay on the layer stack.
pub(crate) struct OverlayEntry {
    pub(crate) widget: Box<dyn Node>,
    /// Modal: nothing below receives input, and it holds the focus.
    pub(crate) blocking: bool,
    /// A press outside `widget.bounds()` closes it.
    pub(crate) dismiss_outside: bool,
    /// Keys go to it before the focused widget (menus).
    pub(crate) takes_keys: bool,
    /// The [`PopupHandle`](crate::popup::PopupHandle) that opened it, told
    /// when the entry goes, whatever removes it.
    pub(crate) owner: Option<crate::popup::Owner>,
    /// Milliseconds since it was pushed, for its enter transition.
    pub(crate) age_ms: u32,
}

impl OverlayEntry {
    pub(crate) fn modal(widget: Box<dyn Node>) -> Self {
        Self {
            widget,
            blocking: true,
            dismiss_outside: false,
            takes_keys: false,
            owner: None,
            age_ms: 0,
        }
    }

    pub(crate) fn popup(widget: Box<dyn Node>) -> Self {
        Self {
            widget,
            blocking: false,
            dismiss_outside: true,
            takes_keys: false,
            owner: None,
            age_ms: 0,
        }
    }

    /// A popup that takes the keys while it is on top (a menu).
    pub(crate) fn menu(widget: Box<dyn Node>) -> Self {
        Self {
            takes_keys: true,
            ..Self::popup(widget)
        }
    }
}

/// A change to the overlay layer, applied by `App` after the event pass.
pub(crate) enum OverlayAction {
    Push(OverlayEntry),
    Pop,
    /// Close the overlay a popup handle opened (by [`Owner::id`](crate::popup::Owner::id)).
    Close(usize),
    ShowToast(ToastId, ToastConfig),
    DismissToast(ToastId),
}

/// Actions queued during one event pass.
pub(crate) type ActionQueue = Rc<RefCell<Vec<OverlayAction>>>;
