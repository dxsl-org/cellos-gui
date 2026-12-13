// SPDX-License-Identifier: MIT OR Apache-2.0
//! The host's open/close/exit rules, with fake windows (no display).

use std::time::Instant;

use winit::event::WindowEvent;
use winit::window::WindowId;

use super::{Host, WindowOpener};
use crate::host_windows::{Slot, Windows};
use crate::{Error, Window};

/// A window that closes when asked to.
struct Fake;

impl Slot for Fake {
    fn event(&mut self, event: &WindowEvent) -> Result<bool, Error> {
        Ok(matches!(event, WindowEvent::CloseRequested))
    }
    fn wake(&mut self) {}
    fn about_to_wait(&mut self) -> Option<Instant> {
        None
    }
}

fn open(opener: &WindowOpener, title: &str) -> super::WindowHandle {
    opener.open_app(Window::new(title, (10, 10)), |_| unreachable!())
}

/// Creates every queued window with ids 1, 2, ….
fn create(windows: &mut Windows<Fake>, next: &mut u64) {
    windows
        .open_pending(|_| {
            *next += 1;
            Ok(Some((WindowId::from(*next), Fake)))
        })
        .unwrap();
}

fn host_with(n: usize) -> (Host, Windows<Fake>) {
    let host = Host::new();
    for i in 0..n {
        open(&host.opener(), &i.to_string());
    }
    let mut windows = Windows::new(host.shared.clone());
    create(&mut windows, &mut 0);
    (host, windows)
}

#[test]
fn host_exits_after_last_window() {
    let (_host, mut windows) = host_with(1);
    assert!(!windows.finished());
    windows
        .event(WindowId::from(1), &WindowEvent::CloseRequested)
        .unwrap();
    assert!(windows.finished());
}

#[test]
fn host_close_one_keeps_other() {
    let (_host, mut windows) = host_with(2);
    windows
        .event(WindowId::from(1), &WindowEvent::CloseRequested)
        .unwrap();
    assert_eq!(windows.len(), 1);
    assert!(!windows.finished());
}

#[test]
fn host_exit_ends_with_windows_open() {
    let (host, windows) = host_with(2);
    host.opener().exit();
    assert!(windows.finished());
}

#[test]
fn host_opener_queues_and_creates_on_next_turn() {
    let (host, mut windows) = host_with(1);
    let handle = open(&host.opener(), "later");
    assert_eq!(handle.id(), None, "created only at the end of the turn");
    assert!(!windows.finished(), "a queued window keeps the loop alive");
    let mut next = 1;
    create(&mut windows, &mut next);
    assert_eq!(handle.id(), Some(WindowId::from(2)));
    assert_eq!(windows.len(), 2);
}

#[test]
fn host_close_by_id_drops_the_window() {
    let (host, mut windows) = host_with(2);
    host.opener().close(WindowId::from(1));
    windows.close_requested();
    assert_eq!(windows.len(), 1);
    assert!(!windows.finished());
}
