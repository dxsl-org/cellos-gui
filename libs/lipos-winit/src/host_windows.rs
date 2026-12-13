// SPDX-License-Identifier: MIT OR Apache-2.0
//! The windows of a [`Host`](crate::Host) and the windows UI code asked for,
//! apart from winit's loop so the open/close/exit rules are testable without
//! a display.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use lipos::render::Renderer;
use lipos::App;
use winit::event::WindowEvent;
use winit::window::WindowId;

use crate::{Error, Window};

/// Builds a window's `App` from its renderer.
pub(crate) type MakeApp = dyn FnOnce(Box<dyn Renderer>) -> App;

/// Makes a window the host drives but Lipos does not draw (a webview).
pub(crate) type MakeCustom =
    dyn FnOnce(
        &winit::event_loop::ActiveEventLoop,
        &crate::WindowOpener,
    ) -> Result<Option<(WindowId, Box<dyn crate::HostWindow>)>, Error>;

/// What a queued window is.
pub(crate) enum Make {
    /// A Lipos app in `window`.
    App(Window, Box<MakeApp>),
    /// Something else, made on the loop.
    Custom(Box<MakeCustom>),
}

/// A window asked for and not yet created.
pub(crate) struct Pending {
    pub(crate) make: Make,
    /// Filled with the window's id once it exists.
    pub(crate) id: Rc<Cell<Option<WindowId>>>,
}

/// What openers share with the loop: the windows to create next turn, and
/// whether UI code asked to end the loop.
#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) queue: RefCell<VecDeque<Pending>>,
    pub(crate) exit: Cell<bool>,
    /// Windows UI code asked to close, closed at the end of the turn.
    pub(crate) closing: RefCell<Vec<WindowId>>,
}

/// One open window, as the loop drives it.
pub(crate) trait Slot {
    /// Feed one event of this window; `true` when the window must close.
    fn event(&mut self, event: &WindowEvent) -> Result<bool, Error>;
    /// A value from another thread arrived for this window's app.
    fn wake(&mut self);
    /// When the loop must wake up next for this window (`None`: on input).
    fn about_to_wait(&mut self) -> Option<Instant>;
}

pub(crate) struct Windows<S> {
    slots: HashMap<WindowId, S>,
    pub(crate) shared: Rc<Shared>,
}

impl<S: Slot> Windows<S> {
    pub(crate) fn new(shared: Rc<Shared>) -> Self {
        Self {
            slots: HashMap::new(),
            shared,
        }
    }

    /// Route `event` to window `id`, dropping the window when it closes.
    pub(crate) fn event(&mut self, id: WindowId, event: &WindowEvent) -> Result<(), Error> {
        let Some(slot) = self.slots.get_mut(&id) else {
            return Ok(());
        };
        if slot.event(event)? {
            self.slots.remove(&id);
        }
        Ok(())
    }

    pub(crate) fn wake(&mut self, id: WindowId) {
        if let Some(slot) = self.slots.get_mut(&id) {
            slot.wake();
        }
    }

    /// Create every queued window with `create`, which returns it with its id.
    /// Windows queued while creating (an app opening another at startup) are
    /// created too. Stops at the first error.
    /// `create` may decline (`None`: nothing to show after all).
    pub(crate) fn open_pending(
        &mut self,
        mut create: impl FnMut(Pending) -> Result<Option<(WindowId, S)>, Error>,
    ) -> Result<(), Error> {
        loop {
            let next = self.shared.queue.borrow_mut().pop_front();
            let Some(pending) = next else {
                return Ok(());
            };
            let handle = pending.id.clone();
            if let Some((id, slot)) = create(pending)? {
                handle.set(Some(id));
                self.slots.insert(id, slot);
            }
        }
    }

    /// Drop the windows UI code asked to close.
    pub(crate) fn close_requested(&mut self) {
        let ids: Vec<WindowId> = self.shared.closing.borrow_mut().drain(..).collect();
        for id in ids {
            self.slots.remove(&id);
        }
    }

    /// The earliest deadline over all windows.
    pub(crate) fn about_to_wait(&mut self) -> Option<Instant> {
        self.slots.values_mut().filter_map(S::about_to_wait).min()
    }

    /// The loop must end: the last window closed, or UI code asked.
    pub(crate) fn finished(&self) -> bool {
        self.shared.exit.get() || (self.slots.is_empty() && self.shared.queue.borrow().is_empty())
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }
}
