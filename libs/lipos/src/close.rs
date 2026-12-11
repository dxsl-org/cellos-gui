// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`CloseHandle`]: lets UI code ask the runner to close the app's window.

extern crate alloc;
use alloc::rc::Rc;
use core::cell::Cell;

/// Asks the platform runner to close the app (a "Close" button). Get one from
/// [`App::close_handle`](crate::App::close_handle) and call
/// [`close`](Self::close) from a handler or callback; the runner closes after
/// the tick it was asked in. Clones share one request.
///
/// ```
/// use lipos::prelude::*;
/// # let renderer = Box::new(lipos::TargetRenderer::new(lipos::render::BufferTarget::new(10, 10)));
/// let mut app = App::new(Space::new(1.0, 1.0), renderer);
/// let close = app.close_handle();
/// let on_close = move || close.close();
/// on_close();
/// assert!(app.take_close_request());
/// ```
#[derive(Clone, Default)]
pub struct CloseHandle {
    requested: Rc<Cell<bool>>,
}

impl CloseHandle {
    /// Ask the runner to close the window.
    pub fn close(&self) {
        self.requested.set(true);
    }

    /// The request, cleared by reading it.
    pub(crate) fn take(&self) -> bool {
        self.requested.replace(false)
    }
}
