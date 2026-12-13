// SPDX-License-Identifier: MIT OR Apache-2.0
//! Values from other threads; needs the `std` feature.
//!
//! [`App::channel`](crate::App::channel) and its kin hand out a [`Sender`];
//! what it sends reaches a receiver on the UI thread at the next tick.
//! However often producers send, the event loop is woken at most once per
//! tick, and a tick takes at most [`DRAIN_CAP`] values from each channel
//! (the rest wait for the next tick, which is scheduled at once), so a
//! burst never stretches a frame.
//!
//! - [`App::channel`](crate::App::channel): every value, one call each;
//!   unbounded, so a producer that outruns the UI grows memory.
//! - [`App::channel_bounded`](crate::App::channel_bounded): at most `cap`
//!   values waiting; [`Sender::try_send`] gives a value back when full.
//! - [`App::channel_batch`](crate::App::channel_batch): what arrived since
//!   the last tick in one call (stream tokens).
//! - [`App::latest`](crate::App::latest): only the newest value (a status,
//!   a progress figure); sending overwrites one not yet received.

extern crate std;
use alloc::{boxed::Box, collections::VecDeque, sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// What wakes the adapter's event loop from any thread.
pub(crate) type Waker = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

/// Most values a tick takes from one channel.
pub const DRAIN_CAP: usize = 256;

/// How a channel keeps values waiting.
#[derive(Clone, Copy)]
enum Mode {
    Unbounded,
    Bounded(usize),
    Latest,
}

/// The queue between the senders and the UI thread.
struct Shared<T> {
    queue: Mutex<VecDeque<T>>,
    mode: Mode,
    /// A wake was asked for and the inbox has not run since: senders skip
    /// waking. Cleared by the inbox before it drains, so a value sent while
    /// it drains wakes again.
    wake_pending: AtomicBool,
    /// The app (and its inbox) is gone.
    closed: AtomicBool,
}

/// Why [`Sender::try_send`] gave the value back.
#[derive(Debug, PartialEq, Eq)]
pub enum TrySendError<T> {
    /// A bounded channel holds `cap` values already.
    Full(T),
    /// The app is gone.
    Disconnected(T),
}

impl<T> core::fmt::Display for TrySendError<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Full(_) => "the channel is full",
            Self::Disconnected(_) => "the app is gone",
        })
    }
}

impl<T: core::fmt::Debug> std::error::Error for TrySendError<T> {}

/// Sends values to a receiver that runs on the UI thread at the app's next
/// tick. Clone it into every thread that sends.
pub struct Sender<T> {
    shared: Arc<Shared<T>>,
    wake: Waker,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            wake: Arc::clone(&self.wake),
        }
    }
}

impl<T: Send> Sender<T> {
    /// Queue `value` and wake the app; `false` when the app is gone or a
    /// bounded channel is full (the value is dropped then).
    pub fn send(&self, value: T) -> bool {
        self.try_send(value).is_ok()
    }

    /// Queue `value` and wake the app, or give it back.
    ///
    /// Errors: [`TrySendError::Full`] when a bounded channel holds its cap,
    /// [`TrySendError::Disconnected`] when the app is gone.
    pub fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        let shared = &*self.shared;
        {
            let mut queue = lock(&shared.queue);
            // Under the lock: the inbox closes before it locks to clear, so a
            // value is never pushed after the clear.
            if shared.closed.load(Ordering::Acquire) {
                return Err(TrySendError::Disconnected(value));
            }
            match shared.mode {
                Mode::Bounded(cap) if queue.len() >= cap => return Err(TrySendError::Full(value)),
                Mode::Latest => queue.clear(),
                _ => {}
            }
            queue.push_back(value);
        }
        wake_once(shared, &self.wake);
        Ok(())
    }

    /// Values waiting for the UI thread.
    pub fn len(&self) -> usize {
        lock(&self.shared.queue).len()
    }

    /// Whether no value is waiting.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The queue, even if a thread panicked while holding it (values are plain
/// data; a half-pushed value cannot exist).
fn lock<T>(queue: &Mutex<VecDeque<T>>) -> std::sync::MutexGuard<'_, VecDeque<T>> {
    queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Wake the event loop unless a wake is pending already.
fn wake_once<T>(shared: &Shared<T>, wake: &Waker) {
    if !shared.wake_pending.swap(true, Ordering::AcqRel) {
        let wake = wake.lock().ok().and_then(|w| w.clone());
        if let Some(wake) = wake {
            wake();
        }
    }
}

/// A receiver the app drains every tick; `true` when anything arrived.
pub(crate) type Inbox = Box<dyn FnMut() -> bool>;

/// Marks the channel closed when the app drops its inbox.
struct CloseOnDrop<T>(Arc<Shared<T>>);

impl<T> Drop for CloseOnDrop<T> {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Release);
        lock(&self.0.queue).clear();
    }
}

/// How the inbox hands values to the app's receiver.
pub(crate) enum Receive<T> {
    /// One call per value.
    Each(Box<dyn Fn(T)>),
    /// One call per tick with what arrived.
    Batch(Box<dyn FnMut(Vec<T>)>),
}

fn new_shared<T>(mode: Mode) -> Arc<Shared<T>> {
    Arc::new(Shared {
        queue: Mutex::new(VecDeque::new()),
        mode,
        wake_pending: AtomicBool::new(false),
        closed: AtomicBool::new(false),
    })
}

/// A sender and the inbox that drains it into `receive`. `cap`: `Some(n)`
/// bounds the queue to `n`; `latest` keeps only the newest value.
pub(crate) fn pair<T: 'static>(
    mut receive: Receive<T>,
    cap: Option<usize>,
    latest: bool,
    wake: &Waker,
) -> (Sender<T>, Inbox) {
    let mode = match (latest, cap) {
        (true, _) => Mode::Latest,
        (false, Some(cap)) => Mode::Bounded(cap.max(1)),
        (false, None) => Mode::Unbounded,
    };
    let shared = new_shared(mode);
    let guard = CloseOnDrop(Arc::clone(&shared));
    let inbox_wake = Arc::clone(wake);
    let mut taken = Vec::new();
    let inbox = Box::new(move || {
        let shared = &*guard.0;
        shared.wake_pending.store(false, Ordering::Release);
        let more = {
            let mut queue = lock(&shared.queue);
            let n = queue.len().min(DRAIN_CAP);
            taken.extend(queue.drain(..n));
            !queue.is_empty()
        };
        // The rest next tick, scheduled now.
        if more {
            wake_once(shared, &inbox_wake);
        }
        let any = !taken.is_empty();
        // Receivers run with the queue unlocked: they may send again.
        match &mut receive {
            Receive::Each(f) => taken.drain(..).for_each(&**f),
            Receive::Batch(f) if any => f(core::mem::take(&mut taken)),
            Receive::Batch(_) => {}
        }
        any
    });
    let sender = Sender {
        shared,
        wake: Arc::clone(wake),
    };
    (sender, inbox)
}
