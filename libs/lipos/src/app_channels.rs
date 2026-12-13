// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ways in from other threads (`std`): see [`crate::channel`].

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use crate::channel::{Receive, Sender};
use crate::App;

impl App {
    /// A way in from other threads: values sent through the returned
    /// [`Sender`](crate::Sender) reach `receive` on this thread at the next
    /// tick (it may set signals), and wake the adapter's event loop.
    ///
    /// ```
    /// use lipos::prelude::*;
    /// use lipos::render::{BufferTarget, TargetRenderer};
    ///
    /// let status = Signal::new(String::from("working"));
    /// let mut app = App::new(Text::new(&status), Box::new(TargetRenderer::new(BufferTarget::new(100, 20))));
    /// let done = app.channel({
    ///     let status = status.clone();
    ///     move |text: String| status.set(text)
    /// });
    /// std::thread::spawn(move || done.send(String::from("done"))).join().unwrap();
    /// app.tick(&[]);
    /// assert_eq!(*status.get(), "done");
    /// ```
    ///
    /// Unbounded: a producer faster than the UI grows the queue; see
    /// [`channel_bounded`](Self::channel_bounded).
    pub fn channel<T: Send + 'static>(&mut self, receive: impl Fn(T) + 'static) -> Sender<T> {
        self.add_channel(Receive::Each(Box::new(receive)), None, false)
    }

    /// Like [`channel`](Self::channel), with at most `cap` values (at least
    /// one) waiting: [`Sender::try_send`] gives a value back when full, so a
    /// producer can wait or drop it.
    pub fn channel_bounded<T: Send + 'static>(
        &mut self,
        cap: usize,
        receive: impl Fn(T) + 'static,
    ) -> Sender<T> {
        self.add_channel(Receive::Each(Box::new(receive)), Some(cap), false)
    }

    /// Values sent since the last tick reach `receive` together, in order,
    /// once per tick (up to [`DRAIN_CAP`](crate::channel::DRAIN_CAP)), e.g.
    /// the tokens of a stream, appended in one go.
    pub fn channel_batch<T: Send + 'static>(
        &mut self,
        receive: impl FnMut(Vec<T>) + 'static,
    ) -> Sender<T> {
        self.add_channel(Receive::Batch(Box::new(receive)), None, false)
    }

    /// Only the newest value sent reaches `receive`: one sent before the
    /// tick took the previous one replaces it (a status, a progress figure).
    pub fn latest<T: Send + 'static>(&mut self, receive: impl Fn(T) + 'static) -> Sender<T> {
        self.add_channel(Receive::Each(Box::new(receive)), None, true)
    }

    fn add_channel<T: Send + 'static>(
        &mut self,
        receive: Receive<T>,
        cap: Option<usize>,
        latest: bool,
    ) -> Sender<T> {
        let (sender, inbox) = crate::channel::pair(receive, cap, latest, &self.waker);
        self.inboxes.push(inbox);
        sender
    }

    /// Run `wake` (from any thread) when a value is sent and no wake is
    /// pending since the last tick: an adapter asks its event loop for a
    /// tick. Values sent before the waker is set wait for the adapter's
    /// first tick, which it must run once attached.
    pub fn set_waker(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.waker.lock() {
            *slot = Some(alloc::sync::Arc::new(wake));
        }
    }
}
