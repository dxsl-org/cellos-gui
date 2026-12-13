// SPDX-License-Identifier: MIT OR Apache-2.0
//! Channels: coalesced wakes, bounds, batches, latest value, drain cap.

extern crate std;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::RefCell;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::channel::{TrySendError, DRAIN_CAP};
use crate::prelude::*;
use crate::render::{BufferTarget, TargetRenderer};

/// An app counting its wakes.
fn app() -> (App, Arc<AtomicUsize>) {
    let mut app = App::new(
        Text::new("x"),
        Box::new(TargetRenderer::new(BufferTarget::new(40, 20))),
    );
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = Arc::clone(&wakes);
    app.set_waker(move || {
        w.fetch_add(1, Ordering::SeqCst);
    });
    (app, wakes)
}

fn log<T: 'static>() -> (Rc<RefCell<Vec<T>>>, impl Fn(T) + 'static) {
    let got = Rc::new(RefCell::new(Vec::new()));
    let g = Rc::clone(&got);
    (got, move |v| g.borrow_mut().push(v))
}

#[test]
fn channel_wakes_once_per_frame() {
    let (mut app, wakes) = app();
    let (got, receive) = log::<u32>();
    let tx = app.channel(receive);
    for i in 0..10_000 {
        tx.send(i % 7);
    }
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    while !tx.is_empty() {
        app.tick(&[]);
    }
    assert_eq!(got.borrow().len(), 10_000);
    tx.send(1);
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        1 + 10_000_usize.div_ceil(DRAIN_CAP),
        "one wake per tick taken, one for the new value"
    );
}

#[test]
fn channel_bounded_reports_full() {
    let (mut app, _w) = app();
    let (got, receive) = log::<u8>();
    let tx = app.channel_bounded(2, receive);
    assert_eq!(tx.try_send(1), Ok(()));
    assert_eq!(tx.try_send(2), Ok(()));
    assert_eq!(tx.try_send(3), Err(TrySendError::Full(3)));
    assert!(!tx.send(4), "send drops on full");
    app.tick(&[]);
    assert_eq!(*got.borrow(), [1, 2]);
    assert_eq!(tx.try_send(5), Ok(()));
}

#[test]
fn channel_batch_delivers_vec_once() {
    let (mut app, _w) = app();
    let batches = Rc::new(RefCell::new(Vec::<Vec<char>>::new()));
    let b = Rc::clone(&batches);
    let tx = app.channel_batch(move |v| b.borrow_mut().push(v));
    "abc".chars().for_each(|c| {
        tx.send(c);
    });
    app.tick(&[]);
    app.tick(&[]);
    assert_eq!(
        *batches.borrow(),
        [Vec::from(['a', 'b', 'c'])],
        "one call, nothing on an empty tick"
    );
}

#[test]
fn latest_keeps_last_value() {
    let (mut app, _w) = app();
    let (got, receive) = log::<u32>();
    let tx = app.latest(receive);
    for p in [10, 40, 90] {
        tx.send(p);
    }
    assert_eq!(tx.len(), 1);
    app.tick(&[]);
    assert_eq!(*got.borrow(), [90]);
}

#[test]
fn drain_cap_carries_rest_and_rewakes() {
    let (mut app, wakes) = app();
    let (got, receive) = log::<usize>();
    let tx = app.channel(receive);
    (0..DRAIN_CAP + 44).for_each(|i| {
        tx.send(i);
    });
    app.tick(&[]);
    assert_eq!(got.borrow().len(), DRAIN_CAP);
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        2,
        "the rest asked for another tick"
    );
    app.tick(&[]);
    assert_eq!(
        *got.borrow(),
        (0..DRAIN_CAP + 44).collect::<Vec<_>>(),
        "all, in order"
    );
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
}

#[test]
fn a_receiver_may_send_on_its_channel() {
    let (mut app, _w) = app();
    let slot: Rc<RefCell<Option<crate::Sender<u8>>>> = Rc::new(RefCell::new(None));
    let (got, push) = log::<u8>();
    let s = Rc::clone(&slot);
    let tx = app.channel(move |v: u8| {
        push(v);
        if v < 3 {
            s.borrow().as_ref().map(|tx| tx.send(v + 1));
        }
    });
    *slot.borrow_mut() = Some(tx.clone());
    tx.send(1);
    for _ in 0..3 {
        app.tick(&[]);
    }
    assert_eq!(*got.borrow(), [1, 2, 3]);
}

#[test]
fn try_send_errors_display() {
    use alloc::string::ToString;
    assert_eq!(TrySendError::Full(1).to_string(), "the channel is full");
}

#[test]
fn dropping_the_app_disconnects() {
    let (mut app, _w) = app();
    let tx = app.channel(|_: u8| {});
    drop(app);
    assert_eq!(tx.try_send(7), Err(TrySendError::Disconnected(7)));
}

#[test]
fn thousand_events_per_sec_queue_bounded() {
    const CAP: usize = 32;
    let (mut app, _w) = app();
    let (got, receive) = log::<u32>();
    let tx = app.channel_bounded(CAP, receive);
    let backoffs = Arc::new(AtomicUsize::new(0));
    let producer = {
        let (tx, backoffs) = (tx.clone(), Arc::clone(&backoffs));
        std::thread::spawn(move || {
            let start = Instant::now();
            for i in 0..500u32 {
                let mut v = i;
                // Back off while the UI catches up: nothing lost, memory bounded.
                while let Err(TrySendError::Full(back)) = tx.try_send(v) {
                    v = back;
                    backoffs.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(1));
                }
                let due = start + Duration::from_millis(u64::from(i));
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
        })
    };
    // A slow UI first (the producer meets the bound), then 60 Hz.
    std::thread::sleep(Duration::from_millis(100));
    while !producer.is_finished() || !tx.is_empty() {
        assert!(tx.len() <= CAP);
        app.tick(&[]);
        std::thread::sleep(Duration::from_millis(16));
    }
    producer.join().unwrap();
    assert!(
        backoffs.load(Ordering::SeqCst) > 0,
        "the bound never applied"
    );
    assert_eq!(*got.borrow(), (0..500).collect::<Vec<_>>());
}
