// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system appearance is written from a platform thread while the UI
//! thread reads it; this binary owns the process-wide state for that check.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use lipos::render::Color;
use lipos::theme::{
    set_system_appearance, system_appearance, system_serial, SystemAppearance, SystemPalette,
};

#[test]
fn a_reader_never_sees_an_accent_older_than_the_serial_it_read() {
    // Accent i is reported with serial i; a reader that reads serial s
    // first must then see accent s or newer. Red is the counter (0–255).
    let done = Arc::new(AtomicBool::new(false));
    let writer = {
        let done = done.clone();
        std::thread::spawn(move || {
            for i in 1..=255u8 {
                for _ in 0..200 {
                    let a = SystemAppearance::DEFAULT
                        .with_palette(SystemPalette::Dark)
                        .with_accent(Some(Color::rgb(i, 200, 255)));
                    set_system_appearance(&a, u32::from(i));
                }
            }
            done.store(true, Ordering::Release);
        })
    };
    while !done.load(Ordering::Acquire) {
        let serial = system_serial();
        let accent = system_appearance().accent;
        if (1..=255).contains(&serial) {
            let red = accent.map_or(0, |c| c.r());
            assert!(u32::from(red) >= serial, "serial {serial}, accent {red}");
        }
    }
    writer.join().unwrap();
}
