// SPDX-License-Identifier: MIT OR Apache-2.0
//! A whole app in one expression, written in Rust (the README's quick start):
//! `cargo run -p lipos-winit --example quick_start`.

use lipos::prelude::*;

fn main() -> Result<(), lipos_winit::Error> {
    let count = Signal::new(0);
    lipos_winit::run("Quick start", (320, 160), move || {
        let inc = count.clone();
        lipos::column![
            Text::new(count.map(|n| format!("Clicked {n} times"))),
            Button::new("Click me").on_clicked(move || inc.update(|n| *n += 1)),
        ]
        .padding(16.0)
        .gap(8.0)
    })
}
