// SPDX-License-Identifier: MIT OR Apache-2.0
//! Writes a design's gallery frames as raw BGRA files for a look at them:
//! `cargo run -p lipos-designs --example gallery -- fluent /tmp/out`
//! writes `fluent-light-0.bgra` … `fluent-dark-4.bgra` (480×560 BGRA each).

#[path = "../tests/common/gallery.rs"]
mod gallery;

use lipos::theme::SystemPalette;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(name), Some(dir)) = (args.next(), args.next()) else {
        eprintln!("usage: gallery <design> <out-dir>");
        std::process::exit(2);
    };
    let Some((_, design)) = gallery::designs().into_iter().find(|(n, _)| *n == name) else {
        eprintln!(
            "unknown design {name}: {:?}",
            gallery::designs().iter().map(|d| d.0).collect::<Vec<_>>()
        );
        std::process::exit(2);
    };
    std::fs::create_dir_all(&dir).unwrap();
    for (palette, tag) in [
        (SystemPalette::Light, "light"),
        (SystemPalette::Dark, "dark"),
    ] {
        for (step, frame) in gallery::frames(design, palette).iter().enumerate() {
            let path = std::path::Path::new(&dir).join(format!("{name}-{tag}-{step}.bgra"));
            std::fs::write(path, frame).unwrap();
        }
    }
}
