// SPDX-License-Identifier: MIT OR Apache-2.0
//! Host benchmark of a long chat history in a `MessageList`.
//!
//! Run with
//! `cargo test --release -p lipos --target x86_64-unknown-linux-gnu --lib -- --ignored --nocapture bench_message_list_sweep`.
//! 5 000 Markdown messages of 1 to 40 lines on a 1920×1080 headless surface,
//! swept from top to bottom in touchpad-pixel steps; reports tick times and
//! the most rows alive at once.

extern crate std;

use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use std::time::Instant;

use super::{KeyedProvider, Markdown, MessageList, ScrollAlign};
use crate::app_runner::App;
use crate::event::{Event, ScrollUnit};
use crate::layout::Point;
use crate::node::Node;
use crate::renderer::TargetRenderer;
use crate::target::BufferTarget;

const MESSAGES: usize = 5_000;

/// Messages whose rows count how many are alive.
struct History {
    texts: Vec<String>,
    alive: Rc<Cell<usize>>,
    most: Rc<Cell<usize>>,
}

/// A Markdown row that counts itself alive.
struct Counted {
    inner: Markdown,
    alive: Rc<Cell<usize>>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.alive.set(self.alive.get() - 1);
    }
}

impl Node for Counted {
    fn layout(
        &mut self,
        c: crate::layout::Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
    ) -> crate::layout::Size {
        self.inner.layout(c, cx)
    }
    fn bounds(&self) -> crate::layout::Rect {
        self.inner.bounds()
    }
    fn translate(&mut self, d: Point) -> bool {
        self.inner.translate(d)
    }
    fn paint(&self, cx: &mut crate::render_ctx::RenderCtx<'_>) {
        self.inner.paint(cx)
    }
    fn event(&mut self, e: &Event, cx: &crate::event::EventCx<'_>) -> bool {
        self.inner.event(e, cx)
    }
}

impl KeyedProvider for History {
    fn len(&self) -> usize {
        self.texts.len()
    }
    fn key(&self, i: usize) -> u64 {
        i as u64
    }
    fn build(&self, i: usize) -> Box<dyn Node> {
        self.alive.set(self.alive.get() + 1);
        self.most.set(self.most.get().max(self.alive.get()));
        Box::new(Counted {
            inner: Markdown::new(self.texts[i].clone()),
            alive: self.alive.clone(),
        })
    }
    fn estimate(&self, i: usize) -> f32 {
        20.0 * self.texts[i].lines().count() as f32
    }
}

fn history() -> Vec<String> {
    let mut seed = 0x9E37_79B9u32;
    (0..MESSAGES)
        .map(|m| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let lines = 1 + seed as usize % 40;
            let mut text = format!("**Message {m}** — `code` and a [link](https://x.org).\n\n");
            for l in 0..lines {
                text.push_str(&format!(
                    "Line {l} of message {m} with some ordinary words in it.\n"
                ));
            }
            text
        })
        .collect()
}

#[test]
#[ignore = "benchmark; run explicitly with --ignored --nocapture"]
fn bench_message_list_sweep() {
    let (alive, most) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let provider = History {
        texts: history(),
        alive: alive.clone(),
        most: most.clone(),
    };
    let list = MessageList::new(provider);
    let handle = list.handle();
    let target = BufferTarget::new(1920, 1080);
    let mut app = App::new(list, Box::new(TargetRenderer::new(target)));
    app.tick(&[]);
    handle.scroll_to_key(0, ScrollAlign::Start);
    app.tick(&[]);
    let settled = alive.get();
    most.set(settled);
    let step = Event::Scroll {
        pos: Point::new(900.0, 500.0),
        delta_x: 0.0,
        delta_y: -700.0,
        unit: ScrollUnit::Pixels,
    };
    let mut ticks = Vec::new();
    let at_bottom = handle.is_at_bottom();
    while !*at_bottom.get() && ticks.len() < 200_000 {
        let start = Instant::now();
        app.tick(core::slice::from_ref(&step));
        ticks.push(start.elapsed().as_nanos() as f64 / 1e6);
    }
    ticks.sort_unstable_by(f64::total_cmp);
    let at = |q: f64| ticks[((ticks.len() - 1) as f64 * q) as usize];
    std::println!(
        "sweep: {} ticks, p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms; rows alive: start {settled}, most {}, end {}",
        ticks.len(),
        at(0.5),
        at(0.95),
        ticks[ticks.len() - 1],
        most.get(),
        alive.get()
    );
}
