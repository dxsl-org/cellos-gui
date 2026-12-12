// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the OS reports about its look (light or dark, accent colour,
//! contrast, reduced motion, text size), shown live with widgets that use it:
//! `cargo run --example appearance`, then change those settings.

use lipos::prelude::*;
use lipos::theme::{system_appearance, system_serial};

fn describe() -> String {
    let a = system_appearance();
    let accent = a.accent.map_or(String::from("the palette's"), |c| {
        format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
    });
    format!(
        "Palette: {:?}\nAccent: {accent}\nContrast: {:?}\nReduced motion: {}\nText scale: {:.2}",
        a.palette, a.contrast, a.reduced_motion, a.text_scale
    )
}

fn main() {
    let result = lipos_winit::run("Lipos appearance", (520, 360), || {
        let report = Signal::new(describe());
        let seen = std::cell::Cell::new(system_serial());
        let poll = {
            let report = report.clone();
            // The app repaints on its own when the appearance changes; the
            // text here is ordinary state, so refresh it from a timer.
            Timer::new(250).repeat(true).on_triggered(move || {
                if seen.replace(system_serial()) != system_serial() {
                    report.set(describe());
                }
            })
        };
        let checked = Signal::new(true);
        let progress = Signal::new(0.6f32);
        lipos::column![
            poll,
            Text::new(report),
            lipos::row![
                Button::new("Button"),
                Checkbox::new(checked).label("Checkbox")
            ]
            .gap(12.0),
            ProgressBar::new(progress),
            TextEdit::new(String::from("Tab here for the focus ring")),
        ]
        .gap(12.0)
        .padding(16.0)
    });
    if let Err(error) = result {
        eprintln!("{error}");
    }
}
