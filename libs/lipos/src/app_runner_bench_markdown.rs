// SPDX-License-Identifier: MIT OR Apache-2.0
//! Host micro-benchmark of a long Markdown document (phase 05 of the
//! unified-API plan).
//!
//! Run with
//! `cargo test --release -p lipos --target x86_64-unknown-linux-gnu -- --ignored --nocapture bench_markdown`.
//! A 5 000-block document sits in a `ScrollArea` on a 1280×800 headless
//! surface; each scenario reports the median of `RUNS` ticks, the layout
//! passes it caused and the Markdown blocks laid out again per tick.
//! `bench_markdown_append` streams a 20 KB chat transcript in ~4-byte chunks:
//! the parse per append (`IncrementalDoc`), and append + tick through a
//! `Markdown::from_source` widget. `bench_markdown_stream` is the append +
//! tick on a 1920×1080 surface (budget: p99 under 1 ms).

extern crate std;

use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use std::time::Instant;

use super::bench::Spy;
use super::App;
use crate::event::Event;
use crate::layout::{Point, Rect};
use crate::renderer::TargetRenderer;
use crate::signal::Signal;
use crate::target::BufferTarget;
use crate::widgets::markdown::parse::{parse, IncrementalDoc};
use crate::widgets::{markdown::Markdown, scroll_area::ScrollArea, MarkdownSource};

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

/// A chat transcript of at least 20 KB, as ~4-byte tokens (1–7 bytes, on
/// char boundaries).
fn streamed_transcript() -> (String, Vec<(usize, usize)>) {
    let chats = [
        include_str!("../tests/data/markdown/chat-1.md"),
        include_str!("../tests/data/markdown/chat-2.md"),
        include_str!("../tests/data/markdown/chat-3.md"),
    ];
    let mut text = String::new();
    while text.len() < 20 * 1024 {
        for chat in chats {
            text.push_str(chat);
            text.push('\n');
        }
    }
    let (mut tokens, mut at, mut seed) = (Vec::new(), 0, 0x2545_F491u32);
    while at < text.len() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let mut end = (at + 1 + seed as usize % 7).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        tokens.push((at, end));
        at = end;
    }
    (text, tokens)
}

/// (p50, p99, max) of `samples`, in microseconds.
fn percentiles(samples: &mut [f64]) -> (f64, f64, f64) {
    samples.sort_unstable_by(f64::total_cmp);
    let at = |q: f64| samples[((samples.len() - 1) as f64 * q) as usize];
    (at(0.5), at(0.99), samples[samples.len() - 1])
}

#[test]
#[ignore = "benchmark; run explicitly with --ignored --nocapture"]
fn bench_markdown_append() {
    let (text, tokens) = streamed_transcript();
    let micros = |start: Instant| start.elapsed().as_nanos() as f64 / 1_000.0;

    let mut doc = IncrementalDoc::default();
    let mut parse_us = Vec::with_capacity(tokens.len());
    for &(a, b) in &tokens {
        let start = Instant::now();
        doc.append(&text[a..b]);
        doc.update();
        parse_us.push(micros(start));
    }
    assert_eq!(doc.blocks(), parse(&text));
    let start = Instant::now();
    let full = parse(&text);
    let one_shot = micros(start);

    let source = MarkdownSource::new("");
    let root = ScrollArea::new(Markdown::from_source(&source));
    let mut app = App::new(
        root,
        Box::new(TargetRenderer::new(BufferTarget::new(1280, 800))),
    );
    app.tick(&[]);
    let mut tick_us = Vec::with_capacity(tokens.len());
    for &(a, b) in &tokens {
        let start = Instant::now();
        source.append(&text[a..b]);
        app.tick(&[]);
        tick_us.push(micros(start));
    }

    std::println!(
        "document: {} bytes, {} top-level blocks, {} appends; one-shot parse {one_shot:.0} us",
        text.len(),
        full.len(),
        tokens.len()
    );
    std::println!("scenario                          p50_us    p99_us    max_us");
    for (name, samples) in [
        ("A1 append + parse", &mut parse_us),
        ("A2 append + tick (1280x800)", &mut tick_us),
    ] {
        let (p50, p99, max) = percentiles(samples);
        std::println!("{name:<30} {p50:>9.1} {p99:>9.1} {max:>9.1}");
    }
}

#[test]
#[ignore = "benchmark; run explicitly with --ignored --nocapture"]
fn bench_markdown_stream() {
    let (text, tokens) = streamed_transcript();
    let source = MarkdownSource::new("");
    let root = ScrollArea::new(Markdown::from_source(&source));
    let target = BufferTarget::new(1920, 1080);
    let mut app = App::new(root, Box::new(TargetRenderer::new(target)));
    app.tick(&[]);
    let mut tick_us = Vec::with_capacity(tokens.len());
    for &(a, b) in &tokens {
        let start = Instant::now();
        source.append(&text[a..b]);
        app.tick(&[]);
        tick_us.push(start.elapsed().as_nanos() as f64 / 1_000.0);
    }
    let (p50, p99, max) = percentiles(&mut tick_us);
    std::println!(
        "S1 append + tick (1920x1080)   p50 {p50:.1} us, p99 {p99:.1} us, max {max:.1} us"
    );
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
    let root = ScrollArea::new(spy);
    let mut app = App::new(
        root,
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
                unit: crate::event::ScrollUnit::Lines,
            }]
        }),
    );
}
