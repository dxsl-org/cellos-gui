// SPDX-License-Identifier: MIT
//! Host micro-benchmark of a long Markdown document (phase 05 of the
//! unified-API plan).
//!
//! Run with
//! `cargo test --release -p viui --target x86_64-unknown-linux-gnu -- --ignored --nocapture bench_markdown`.
//! A 5 000-block document sits in a `ScrollArea` on a 1280×800 headless
//! surface; each scenario reports the median of `RUNS` ticks, the layout
//! passes it caused and the Markdown blocks laid out again per tick.

extern crate std;

use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use std::time::Instant;

use super::bench::Spy;
use super::ViApp;
use crate::event::Event;
use crate::layout::{Point, Rect};
use crate::node_widgets::{markdown::Markdown, scroll_area::ScrollArea};
use crate::renderer::TargetRenderer;
use crate::signal::Signal;
use crate::target::BufferTarget;

const RUNS: usize = 31;
const BLOCKS: usize = 5_000;

fn document(edited: &str) -> String {
    (0..BLOCKS)
        .map(|i| match i {
            2 => format!("Block {i:05} is **edited** {edited}.\n\n"),
            _ if i % 50 == 0 => format!("## Section {i:05}\n\n"),
            _ => format!("Block {i:05} has **bold**, `code` and a [link](https://cellos.org).\n\n"),
        })
        .collect()
}

#[test]
#[ignore = "benchmark; run explicitly with --ignored --nocapture"]
fn bench_markdown_document() {
    let source = Signal::new(document("ab"));
    let markdown = Markdown::new(&source);
    let blocks = markdown.block_layout_counter();
    let layouts = Rc::new(Cell::new(0));
    let spy = Spy {
        inner: markdown,
        bounds: Rc::new(Cell::new(Rect::ZERO)),
        layouts: layouts.clone(),
    };
    let root = ScrollArea::new(Box::new(spy));
    let mut app = ViApp::new(
        Box::new(root),
        Box::new(TargetRenderer::new(BufferTarget::new(1280, 800))),
    );
    app.tick(&[]);

    let mut measure = |step: &mut dyn FnMut(usize) -> Vec<Event>| {
        let (before, blocks_before) = (layouts.get(), blocks());
        let mut samples = Vec::with_capacity(RUNS);
        for i in 0..RUNS {
            let events = step(i);
            let start = Instant::now();
            app.tick(&events);
            samples.push(start.elapsed().as_micros());
        }
        samples.sort_unstable();
        let per_tick = |n: u32| n as f32 / RUNS as f32;
        let laid = per_tick(layouts.get() - before);
        (samples[RUNS / 2], laid, per_tick(blocks() - blocks_before))
    };
    std::println!("scenario                    blocks   median_us  layouts/tick  blocks/tick");
    let report = |name: &str, (us, laid, relaid): (u128, f32, f32)| {
        std::println!("{name:<26} {BLOCKS:>7} {us:>11} {laid:>13.2} {relaid:>12.2}");
    };
    report(
        "M1 edit one block",
        measure(&mut |i| {
            source.set(document(if i % 2 == 0 { "ba" } else { "ab" }));
            Vec::new()
        }),
    );
    report(
        "M2 scroll",
        measure(&mut |i| {
            let delta_y = if i % 2 == 0 { -1.0 } else { 1.0 };
            alloc::vec![Event::Scroll {
                delta_x: 0.0,
                pos: Point::new(640.0, 400.0),
                delta_y,
            }]
        }),
    );
}
