// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reactive `Signal<T>` — fine-grained dependency tracking.
//!
//! # Subscription lifetime
//!
//! Subscriptions stay alive as long as the returned `SubscriptionHandle` is alive.
//! Dropping the handle deactivates the callback on the next `notify()` pass.
//! Widgets must store handles in their struct fields to maintain subscriptions.
//!
//! # Re-entrancy
//!
//! Calling `Signal::set` from within a subscriber (e.g. clamping the value)
//! stores the value and schedules one more notification pass once the current
//! pass ends, so every subscriber — and every `Computed` — ends on the final
//! value. Extra passes are capped at `MAX_RENOTIFY` (8) to stop subscribers that keep
//! changing the value from looping forever.

extern crate alloc;
use alloc::{
    rc::{Rc, Weak},
    vec::Vec,
};
use core::cell::{Cell, Ref, RefCell};

// ─── SubscriptionHandle ───────────────────────────────────────────────────────

/// Runs its function when dropped.
pub(crate) struct OnDrop(Option<alloc::boxed::Box<dyn FnOnce()>>);

impl Drop for OnDrop {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

impl SubscriptionHandle {
    /// A handle that runs `f` when dropped: something registered elsewhere
    /// (a shortcut) that lives as long as the node's subscriptions.
    pub(crate) fn on_drop(f: impl FnOnce() + 'static) -> Self {
        Self {
            _keep: Keep::Guard(OnDrop(Some(alloc::boxed::Box::new(f)))),
        }
    }
}

/// Keeps a subscription alive. Dropping this value unsubscribes the callback.
///
/// Store in a struct field for the subscription to remain active.
pub struct SubscriptionHandle {
    // Holds external strong ref to the Rc<dyn Fn()> inside SignalInner::subs.
    // Drop → strong_count on inner Rc falls to 1 → pruned on the next
    // notify() or subscribe().
    _keep: Keep,
}

/// The subscriber a handle keeps alive (held, never read).
#[allow(dead_code)]
enum Keep {
    Signal(Rc<dyn Fn()>),
    Model(Rc<dyn Fn(&crate::model::ModelEvent)>),
    Guard(OnDrop),
}

impl SubscriptionHandle {
    /// A handle keeping a model subscriber alive.
    pub(crate) fn holding(f: Rc<dyn Fn(&crate::model::ModelEvent)>) -> Self {
        Self {
            _keep: Keep::Model(f),
        }
    }
}

// ─── SignalInner<T> ───────────────────────────────────────────────────────────

struct SignalInner<T: 'static> {
    value: RefCell<T>,
    subs: RefCell<Vec<Rc<dyn Fn()>>>,
    notifying: Cell<bool>,
    /// The value changed during a notification pass: run another one.
    renotify: Cell<bool>,
    /// What [`Signal::follow`] keeps alive: the subscription on each source,
    /// and the computation that source is the output of.
    followed: RefCell<Vec<(SubscriptionHandle, Option<Rc<Link>>)>>,
}

/// Extra notification passes after re-entrant sets (see module docs).
const MAX_RENOTIFY: u32 = 8;

// ─── Signal<T> ───────────────────────────────────────────────────────────────

/// Reactive value container. Cloning shares the same underlying cell.
///
/// When `set()` or `update()` is called, all live subscribers are notified
/// synchronously before the method returns.
pub struct Signal<T: 'static> {
    inner: Rc<SignalInner<T>>,
}

impl<T: 'static> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

/// A `Signal` reference that does not keep the value alive: for observers
/// stored in the signal's own subscriptions, where a strong clone would form
/// a cycle that outlives the widget.
pub struct WeakSignal<T: 'static> {
    inner: Weak<SignalInner<T>>,
}

impl<T: 'static> Clone for WeakSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Weak::clone(&self.inner),
        }
    }
}

impl<T: 'static> WeakSignal<T> {
    /// The signal, unless every `Signal` clone has been dropped.
    pub fn upgrade(&self) -> Option<Signal<T>> {
        self.inner.upgrade().map(|inner| Signal { inner })
    }
}

impl<T: 'static> Signal<T> {
    /// A new signal holding `value`, with no subscribers.
    pub fn new(value: T) -> Self {
        Self {
            inner: Rc::new(SignalInner {
                value: RefCell::new(value),
                subs: RefCell::new(Vec::new()),
                notifying: Cell::new(false),
                renotify: Cell::new(false),
                followed: RefCell::new(Vec::new()),
            }),
        }
    }

    /// Borrow the current value. Do not hold across a `set()` call.
    pub fn get(&self) -> Ref<'_, T> {
        self.inner.value.borrow()
    }

    /// A copy of the current value. No borrow outlives the call, so the same
    /// expression may set this signal: `count.set(count.value() + 1)`.
    pub fn value(&self) -> T
    where
        T: Clone,
    {
        self.inner.value.borrow().clone()
    }

    /// Replace the value and notify all live subscribers.
    pub fn set(&self, value: T) {
        *self.inner.value.borrow_mut() = value;
        self.notify();
    }

    /// Mutate the value in-place and notify all live subscribers.
    pub fn update<F: FnOnce(&mut T)>(&self, f: F) {
        f(&mut self.inner.value.borrow_mut());
        self.notify();
    }

    /// Register a callback; returns a handle that keeps the subscription alive.
    ///
    /// Drops the entries of dropped handles first, so a signal that is
    /// re-subscribed on every layout but never set stays bounded.
    pub fn subscribe<F: Fn() + 'static>(&self, f: F) -> SubscriptionHandle {
        let rc: Rc<dyn Fn()> = Rc::new(f);
        let handle_rc = Rc::clone(&rc);
        let mut subs = self.inner.subs.borrow_mut();
        // notify() walks `subs` by index; pruning under it would skip entries.
        if !self.inner.notifying.get() {
            subs.retain(|rc| Rc::strong_count(rc) > 1);
        }
        subs.push(rc);
        SubscriptionHandle {
            _keep: Keep::Signal(handle_rc),
        }
    }

    /// Take `source`'s value now and each time it changes, for as long as this
    /// signal lives. `source` is anything a widget property takes: a
    /// `Signal`, a `Computed` or a constant.
    ///
    /// Each call *adds* a source; it does not replace earlier ones. A signal
    /// may follow several (a component property bound by its parent and
    /// shared `@=` with a child's widget follows both), and the latest change
    /// of any of them wins, as does a direct `set`. There is no unfollow: to
    /// switch sources, follow one signal you set yourself.
    pub fn follow(&self, source: impl Into<crate::value::Value<T>>)
    where
        T: Clone + PartialEq,
    {
        let (source, link) = source.into().into_parts();
        let now = source.get().clone();
        self.set_if_changed(now);
        // Weak both ways: two signals that follow each other (`bind`) must not
        // keep each other alive.
        let (from, to) = (source.downgrade(), self.downgrade());
        let handle = source.subscribe(move || {
            if let (Some(from), Some(to)) = (from.upgrade(), to.upgrade()) {
                let value = from.get().clone();
                to.set_if_changed(value);
            }
        });
        self.inner.followed.borrow_mut().push((handle, link));
    }

    /// Share one value with `other` both ways: this signal takes `other`'s
    /// value now, and a change of either sets the other.
    pub fn bind(&self, other: &Signal<T>)
    where
        T: Clone + PartialEq,
    {
        self.follow(other);
        other.follow(self);
    }

    /// Keep `handle` alive as long as this signal lives: a subscription that
    /// belongs with the value (feeding a worker each time it changes) needs
    /// no other owner.
    pub fn keep(&self, handle: SubscriptionHandle) {
        self.inner.followed.borrow_mut().push((handle, None));
    }

    /// `set`, unless the value is already `value` (no notification then).
    fn set_if_changed(&self, value: T)
    where
        T: PartialEq,
    {
        let same = *self.get() == value;
        if !same {
            self.set(value);
        }
    }

    /// A reference that does not keep this signal alive.
    pub fn downgrade(&self) -> WeakSignal<T> {
        WeakSignal {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// Derive a `Computed<U>` that updates whenever this signal changes.
    pub fn map<U: 'static, F: Fn(&T) -> U + 'static>(&self, f: F) -> Computed<U> {
        self.map_after(f, None)
    }

    /// Pair this signal's value with `other`'s, updated when either changes:
    /// `a.zip(&b).map(|(a, b)| a + b)` follows both.
    pub fn zip<B: Clone + 'static>(&self, other: &Signal<B>) -> Computed<(T, B)>
    where
        T: Clone,
    {
        zip(self, other, None)
    }

    /// `map`, also keeping `upstream` (the computation this signal is the
    /// output of) alive.
    fn map_after<U: 'static, F: Fn(&T) -> U + 'static>(
        &self,
        f: F,
        upstream: Option<Rc<Link>>,
    ) -> Computed<U> {
        let initial = f(&self.inner.value.borrow());
        let out = Signal::new(initial);
        let out_clone = out.clone();
        // Weak: the closure lives in this signal's own subscriptions.
        let source = self.downgrade();
        let handle = self.subscribe(move || {
            if let Some(source) = source.upgrade() {
                let new_val = f(&source.inner.value.borrow());
                out_clone.set(new_val);
            }
        });
        Computed {
            signal: out,
            link: Rc::new(Link {
                _handles: alloc::vec![handle],
                _upstream: upstream,
                _sources: alloc::vec![Rc::new(self.clone()) as Rc<dyn core::any::Any>],
            }),
        }
    }

    fn notify(&self) {
        if self.inner.notifying.get() {
            self.inner.renotify.set(true);
            return;
        }
        self.inner.notifying.set(true);
        for _ in 0..=MAX_RENOTIFY {
            self.inner.renotify.set(false);
            self.notify_pass();
            if !self.inner.renotify.get() {
                break;
            }
        }
        self.inner.renotify.set(false);
        self.inner.notifying.set(false);
    }

    /// Call every live subscriber once, in subscription order.
    fn notify_pass(&self) {
        let len = self.inner.subs.borrow().len();
        let mut any_dead = false;
        for i in 0..len {
            // Check liveness before cloning so strong_count is unmodified by us.
            // count == 1 → only subs Vec holds a ref → handle was dropped.
            let is_live = self
                .inner
                .subs
                .borrow()
                .get(i)
                .map(|rc| Rc::strong_count(rc) > 1)
                .unwrap_or(false);
            if !is_live {
                any_dead = true;
                continue;
            }
            // Borrow again to clone and call — previous borrow already released.
            let sub = self.inner.subs.borrow().get(i).cloned();
            if let Some(rc) = sub {
                rc();
            }
        }
        // Prune dead entries only when a handle was actually dropped.
        // In steady state (all handles alive), retain() is never called — zero O(n) scan.
        if any_dead {
            self.inner
                .subs
                .borrow_mut()
                .retain(|rc| Rc::strong_count(rc) > 1);
        }
    }
}

// ─── Computed<T> ─────────────────────────────────────────────────────────────

/// Read-only derived signal that updates when its source signal changes.
///
/// It keeps its source alive and tracking while any clone of it (or a `Computed` mapped
/// from it, or a widget property built from it) is alive.
pub struct Computed<T: 'static> {
    signal: Signal<T>,
    link: Rc<Link>,
}

/// The subscription that keeps a `Computed` updated, and the one it derives from.
pub(crate) struct Link {
    _handles: Vec<SubscriptionHandle>,
    _upstream: Option<Rc<Link>>,
    /// The signals it reads: a derived value keeps them alive, so a source
    /// nothing else holds (a list's `length_of`) still drives it. No cycle:
    /// a source holds only the subscription, never the `Link`.
    _sources: Vec<Rc<dyn core::any::Any>>,
}

impl<T: 'static> Clone for Computed<T> {
    fn clone(&self) -> Self {
        Self {
            signal: self.signal.clone(),
            link: Rc::clone(&self.link),
        }
    }
}

impl<T: 'static> Computed<T> {
    /// The current value.
    pub fn get(&self) -> Ref<'_, T> {
        self.signal.get()
    }

    /// Derive a `Computed<U>` from this one; it keeps this one tracking.
    pub fn map<U: 'static, F: Fn(&T) -> U + 'static>(&self, f: F) -> Computed<U> {
        self.signal.map_after(f, Some(Rc::clone(&self.link)))
    }

    /// Pair this value with `other`'s; it updates when either changes and
    /// keeps this one tracking.
    pub fn zip<B: Clone + 'static>(&self, other: &Signal<B>) -> Computed<(T, B)>
    where
        T: Clone,
    {
        zip(&self.signal, other, Some(Rc::clone(&self.link)))
    }

    /// Subscribe to changes in the computed output.
    pub fn subscribe<F: Fn() + 'static>(&self, f: F) -> SubscriptionHandle {
        self.signal.subscribe(f)
    }

    /// The output signal and what keeps it updated (hold both).
    pub(crate) fn into_parts(self) -> (Signal<T>, Rc<Link>) {
        (self.signal, self.link)
    }
}

/// Both values, kept fresh while the pair lives.
fn zip<A: Clone + 'static, B: Clone + 'static>(
    a: &Signal<A>,
    b: &Signal<B>,
    upstream: Option<Rc<Link>>,
) -> Computed<(A, B)> {
    let out = Signal::new((a.get().clone(), b.get().clone()));
    let (weak_a, weak_b, target) = (a.downgrade(), b.downgrade(), out.clone());
    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        if let (Some(a), Some(b)) = (weak_a.upgrade(), weak_b.upgrade()) {
            let pair = (a.get().clone(), b.get().clone());
            target.set(pair);
        }
    });
    let on_b = Rc::clone(&refresh);
    let handles = alloc::vec![a.subscribe(move || refresh()), b.subscribe(move || on_b())];
    Computed {
        signal: out,
        link: Rc::new(Link {
            _handles: handles,
            _upstream: upstream,
            _sources: alloc::vec![
                Rc::new(a.clone()) as Rc<dyn core::any::Any>,
                Rc::new(b.clone()),
            ],
        }),
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use alloc::rc::Rc;
    use core::cell::Cell;

    #[test]
    fn a_zip_follows_every_source_through_its_chain() {
        let a = Signal::new(1);
        let b = Signal::new(10);
        let c = Signal::new(100);
        let sum = a.zip(&b).zip(&c).map(|((a, b), c)| a + b + c);
        assert_eq!(*sum.get(), 111);
        b.set(20);
        c.set(200);
        a.set(2);
        assert_eq!(*sum.get(), 222);
    }

    #[test]
    fn a_mapped_computed_keeps_its_whole_chain_tracking() {
        let source = Signal::new(1);
        let doubled = source.map(|n| n * 2);
        let text = doubled.map(|n| alloc::format!("{n}"));
        let copy = text.clone();
        drop((doubled, text));
        source.set(5);
        assert_eq!(&*copy.get(), "10");
    }

    #[test]
    fn set_notifies_subscriber() {
        let sig = Signal::new(0i32);
        let fired = Rc::new(Cell::new(0u32));
        let fired2 = Rc::clone(&fired);
        let _h = sig.subscribe(move || fired2.set(fired2.get() + 1));
        sig.set(1);
        assert_eq!(fired.get(), 1);
        sig.set(2);
        assert_eq!(fired.get(), 2);
    }

    #[test]
    fn dropped_handle_stops_only_its_subscription() {
        let sig = Signal::new(0i32);
        let retained_calls = Rc::new(Cell::new(0u32));
        let retired_calls = Rc::new(Cell::new(0u32));
        let retained = Rc::clone(&retained_calls);
        let retired = Rc::clone(&retired_calls);
        let _retained_handle = sig.subscribe(move || retained.set(retained.get() + 1));
        let retired_handle = sig.subscribe(move || retired.set(retired.get() + 1));

        sig.set(1);
        drop(retired_handle);
        sig.update(|value| *value += 1);

        assert_eq!(retained_calls.get(), 2);
        assert_eq!(retired_calls.get(), 1);
    }

    #[test]
    fn map_updates_computed() {
        let sig = Signal::new(3i32);
        let doubled = sig.map(|n| n * 2);
        assert_eq!(*doubled.get(), 6);
        sig.set(5);
        assert_eq!(*doubled.get(), 10);
    }

    #[test]
    fn a_clamping_subscriber_leaves_every_reader_on_the_final_value() {
        let sig = Signal::<i32>::new(0);
        let writer = sig.clone();
        let _clamp = sig.subscribe(move || {
            if *writer.get() > 10 {
                writer.set(10);
            }
        });
        let doubled = sig.map(|v| v * 2);
        let reader = sig.clone();
        let seen = Rc::new(Cell::new(0));
        let seen_in_callback = Rc::clone(&seen);
        let _reader = sig.subscribe(move || seen_in_callback.set(*reader.get()));

        sig.set(50);

        assert_eq!(*sig.get(), 10);
        assert_eq!(
            *doubled.get(),
            20,
            "Computed must not keep the clamped-away value"
        );
        assert_eq!(seen.get(), 10);
    }

    #[test]
    fn a_subscriber_that_always_writes_stops_after_the_pass_cap() {
        let sig = Signal::<i32>::new(0);
        let writer = sig.clone();
        let _writer = sig.subscribe(move || writer.set(99));
        let calls = Rc::new(Cell::new(0u32));
        let calls_in_callback = Rc::clone(&calls);
        let _reader = sig.subscribe(move || calls_in_callback.set(calls_in_callback.get() + 1));

        sig.set(1);

        assert_eq!(*sig.get(), 99);
        assert_eq!(calls.get(), MAX_RENOTIFY + 1);
    }

    #[test]
    fn dirty_rect_union() {
        use crate::dirty::DirtyRect;
        use crate::layout::Rect;
        let mut d = DirtyRect::new();
        assert!(d.take().is_none());
        d.mark(Rect::new(0.0, 0.0, 10.0, 10.0));
        d.mark(Rect::new(20.0, 0.0, 10.0, 10.0));
        let r = d.take().unwrap();
        assert_eq!(r.x, 0.0);
        assert_eq!(r.w, 30.0);
        assert!(d.take().is_none());
    }
}

#[cfg(test)]
mod follow_tests {
    use super::Signal;

    #[test]
    fn following_adds_a_source_and_the_latest_change_wins() {
        // A component property: shared with a child's widget, then bound by
        // the parent. Both directions must keep working.
        let note = Signal::new(0);
        let child_field = Signal::new(0);
        child_field.bind(&note);
        let parent_value = Signal::new(1);
        note.follow(&parent_value);
        assert_eq!((note.value(), child_field.value()), (1, 1));
        parent_value.set(2);
        assert_eq!((note.value(), child_field.value()), (2, 2));
        child_field.set(3);
        assert_eq!(
            note.value(),
            3,
            "an edit in the child still reaches the property"
        );

        let a = Signal::new(10);
        let b = Signal::new(20);
        let dst = Signal::new(0);
        dst.follow(&a);
        dst.follow(&b);
        assert_eq!(dst.value(), 20);
        a.set(11);
        assert_eq!(dst.value(), 11, "earlier sources stay followed");
    }
}
