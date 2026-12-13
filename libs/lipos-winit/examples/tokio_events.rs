// SPDX-License-Identifier: MIT OR Apache-2.0
//! A tokio task sends 1 000 events a second for five seconds; the UI shows
//! how many arrived and how many wait. The event loop wakes at most once a
//! frame, and goes idle once the producer stops.
//! `cargo run -p lipos-winit --example tokio_events` (`--smoke`: one second,
//! then close).

use std::time::Duration;

use lipos::prelude::*;

fn main() -> Result<(), lipos_winit::Error> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    let seconds: u32 = if smoke { 1 } else { 5 };
    lipos_winit::Window::new("Lipos: tokio events", (420, 160)).run_app(move |renderer| {
        let received = Signal::new(0u32);
        let waiting = Signal::new(0usize);
        let done = Signal::new(false);
        let close = Callback::<()>::new();
        let mut app = App::new(ui(&received, &waiting, &done), renderer)
            .with_font(lipos_fonts::INTER_REGULAR, 16.0);
        let finish = {
            let (done, received, close) = (done.clone(), received.clone(), close.clone());
            move || {
                done.set(true);
                println!("tokio_events: received {}", *received.get());
                if smoke {
                    close.call(());
                }
            }
        };
        // Events in batches, one call a tick; `None` (in order after them)
        // ends the stream. The queue length as a status.
        let events = app.channel_batch({
            let received = received.clone();
            move |batch: Vec<Option<u32>>| {
                let n = batch.iter().flatten().count() as u32;
                received.update(|r| *r += n);
                if batch.last() == Some(&None) {
                    finish();
                }
            }
        });
        let status = app.latest({
            let waiting = waiting.clone();
            move |n: usize| waiting.set(n)
        });
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build();
            rt.expect("a tokio runtime").block_on(async move {
                let mut tick = tokio::time::interval(Duration::from_millis(1));
                for i in 0..seconds * 1000 {
                    tick.tick().await;
                    events.send(Some(i));
                    status.send(events.len());
                }
                events.send(None);
            });
        });
        let handle = app.close_handle();
        close.set(move |()| handle.close());
        app
    })
}

fn ui(received: &Signal<u32>, waiting: &Signal<usize>, done: &Signal<bool>) -> impl IntoNode {
    lipos::column![
        Text::new(received.map(|n| format!("Received: {n}"))),
        Text::new(waiting.map(|n| format!("Waiting: {n}"))),
        Text::new(done.map(|d| String::from(if *d {
            "Producer done: idle"
        } else {
            "Producing…"
        }))),
    ]
    .padding(16.0)
    .gap(8.0)
}
