// SPDX-License-Identifier: MIT OR Apache-2.0
//! Values from other threads ([`App::channel`](crate::App::channel)); needs
//! the `std` feature.

extern crate std;
use alloc::{boxed::Box, sync::Arc};
use std::sync::{mpsc, Mutex};

/// What wakes the adapter's event loop from any thread.
pub(crate) type Waker = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

/// Sends values to a receiver that runs on the UI thread at the app's next
/// tick. Clone it into every thread that sends.
pub struct Sender<T> {
    tx: mpsc::Sender<T>,
    wake: Waker,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            wake: Arc::clone(&self.wake),
        }
    }
}

impl<T: Send> Sender<T> {
    /// Queue `value` and wake the app; `false` when the app is gone.
    pub fn send(&self, value: T) -> bool {
        let sent = self.tx.send(value).is_ok();
        let wake = self.wake.lock().ok().and_then(|w| w.clone());
        if let Some(wake) = wake {
            wake();
        }
        sent
    }
}

/// A receiver the app drains every tick; `true` when anything arrived.
pub(crate) type Inbox = Box<dyn FnMut() -> bool>;

pub(crate) fn pair<T: 'static>(receive: impl Fn(T) + 'static, wake: &Waker) -> (Sender<T>, Inbox) {
    let (tx, rx) = mpsc::channel();
    let inbox = Box::new(move || {
        let mut any = false;
        while let Ok(value) = rx.try_recv() {
            receive(value);
            any = true;
        }
        any
    });
    let sender = Sender {
        tx,
        wake: Arc::clone(wake),
    };
    (sender, inbox)
}
