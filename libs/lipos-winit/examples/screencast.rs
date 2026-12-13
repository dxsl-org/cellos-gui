// SPDX-License-Identifier: MIT OR Apache-2.0
//! A 1280 × 800 "screencast" at 30 fps into one `Texture`: a thread draws
//! the frames and hands them over through a bounded channel; the buffers
//! travel back for reuse, so nothing is allocated per frame.
//! `cargo run -p lipos-winit --example screencast` (`--smoke`: 30 frames,
//! then close).

use std::sync::mpsc;
use std::time::Duration;

use lipos::prelude::*;
use lipos::widgets::{Fit, Image};
use lipos::TrySendError;

const W: u32 = 1280;
const H: u32 = 800;

/// Frame `n`: moving diagonal bands.
fn draw(n: u32, px: &mut [u8]) {
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % W, i as u32 / W);
        let band = ((x + y + n * 8) / 40).is_multiple_of(2);
        p.copy_from_slice(if band {
            &[200, 120, 40, 255]
        } else {
            &[40, 40, 40, 255]
        });
    }
}

fn main() -> Result<(), lipos_winit::Error> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    lipos_winit::Window::new("Lipos: screencast", (800, 540)).run_app(move |renderer| {
        let texture = Texture::new(W, H);
        let shown = Signal::new(0u32);
        let close = Callback::<()>::new();
        let mut app = App::new(
            lipos::column![
                Image::texture(texture.clone())
                    .width(768.0)
                    .height(480.0)
                    .fit(Fit::Contain),
                Text::new(shown.map(|n| format!("Frames: {n}"))),
            ]
            .padding(12.0)
            .gap(8.0),
            renderer,
        )
        .with_font(lipos_fonts::INTER_REGULAR, 16.0);
        // Spent buffers go back to the producer.
        let (spent_tx, spent_rx) = mpsc::channel::<Vec<u8>>();
        let id = texture.id();
        let frames = app.channel_bounded(2, {
            let (shown, close) = (shown.clone(), close.clone());
            move |frame: Vec<u8>| {
                texture.update_from(W, H, &frame);
                let _ = spent_tx.send(frame);
                shown.update(|n| *n += 1);
                if smoke && *shown.get() == 30 {
                    println!("screencast: 30 frames, id stable: {}", texture.id() == id);
                    close.call(());
                }
            }
        });
        std::thread::spawn(move || {
            let mut pool: Vec<Vec<u8>> = (0..3).map(|_| vec![0u8; (W * H * 4) as usize]).collect();
            for n in 0.. {
                let mut frame = pool
                    .pop()
                    .or_else(|| spent_rx.recv().ok())
                    .expect("a buffer");
                draw(n, &mut frame);
                match frames.try_send(frame) {
                    Ok(()) => {}
                    // The UI is behind: skip this frame, keep the buffer.
                    Err(TrySendError::Full(frame)) => pool.push(frame),
                    Err(TrySendError::Disconnected(_)) => return,
                }
                while let Ok(back) = spent_rx.try_recv() {
                    pool.push(back);
                }
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        let handle = app.close_handle();
        close.set(move |()| handle.close());
        app
    })
}
