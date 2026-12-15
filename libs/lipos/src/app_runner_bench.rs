// SPDX-License-Identifier: MIT OR Apache-2.0
//! Host micro-benchmark of `App::tick` (phase 02 of the unified-API plan).
//!
//! Run with
//! `cargo test --release -p lipos --target x86_64-unknown-linux-gnu -- --ignored --nocapture bench_retained`.
//! A tree of `n` rows (label + progress bar + button) renders into a
//! 1280×800 headless surface; each scenario reports the median of
//! `RUNS` ticks together with the layout passes it caused.

extern crate std;

use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use std::time::Instant;

use super::App;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::renderer::TargetRenderer;
use crate::signal::{Signal, SubscriptionHandle};
use crate::target::BufferTarget;
use crate::widgets::{button::Button, plain_text::Text, progress_bar::ProgressBar};

const RUNS: usize = 31;

/// Counts layout passes of the wrapped node and records its bounds, so a
/// scenario can aim the pointer at it and report how much layout it caused.
pub(super) struct Spy<N: Node> {
    pub(super) inner: N,
    pub(super) bounds: Rc<Cell<Rect>>,
    pub(super) layouts: Rc<Cell<u32>>,
}

impl<N: Node> Node for Spy<N> {
    fn layout(&mut self, c: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.layouts.set(self.layouts.get() + 1);
        let size = self.inner.layout(c, cx);
        self.bounds.set(self.inner.bounds());
        size
    }
    fn measure(&mut self, c: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.measure(c, cx)
    }
    fn layout_in_place(&mut self, cx: &mut crate::layout::LayoutCx<'_>) -> bool {
        self.inner.layout_in_place(cx)
    }
    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }
    fn translate(&mut self, d: Point) -> bool {
        self.inner.translate(d)
    }
    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx)
    }
    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }
    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.inner.collect_dirty_handles(region)
    }
    fn is_focusable(&self) -> bool {
        self.inner.is_focusable()
    }
    fn activate(&mut self, cx: &EventCx<'_>) -> bool {
        self.inner.activate(cx)
    }
    fn child_count(&self) -> usize {
        self.inner.child_count()
    }
    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.inner.child(index)
    }
    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.inner.child_mut(index)
    }
}

struct Fixture {
    app: App,
    texts: Vec<Signal<String>>,
    values: Vec<Signal<f32>>,
    /// Bounds of the first and second button, both on screen.
    buttons: [Rc<Cell<Rect>>; 2],
    /// Layout passes of the root (one per full relayout).
    layouts: Rc<Cell<u32>>,
}

fn fixture(n: usize) -> Fixture {
    let mut texts = Vec::with_capacity(n);
    let mut values = Vec::with_capacity(n);
    let buttons = [
        Rc::new(Cell::new(Rect::ZERO)),
        Rc::new(Cell::new(Rect::ZERO)),
    ];
    let mut rows: Vec<Box<dyn Node>> = Vec::with_capacity(n);
    for i in 0..n {
        let text = Signal::new(format!("Row {i:05} ab"));
        let value = Signal::new(0.25f32);
        let button: Box<dyn Node> = match buttons.get(i) {
            Some(spy) => Box::new(Spy {
                inner: Button::new("Go"),
                bounds: spy.clone(),
                layouts: Rc::new(Cell::new(0)),
            }),
            None => Box::new(Button::new("Go")),
        };
        rows.push(Box::new(
            crate::widgets::FlexBox::row()
                .hug()
                .with_children(alloc::vec![
                    Box::new(Text::new(text.clone())) as Box<dyn Node>,
                    button,
                    Box::new(ProgressBar::new(value.clone())),
                ]),
        ));
        texts.push(text);
        values.push(value);
    }
    let layouts = Rc::new(Cell::new(0));
    let root = Spy {
        inner: crate::widgets::FlexBox::column().hug().with_children(rows),
        bounds: Rc::new(Cell::new(Rect::ZERO)),
        layouts: layouts.clone(),
    };
    let mut app = App::new(
        root,
        Box::new(TargetRenderer::new(BufferTarget::new(1280, 800))),
    );
    app.tick(&[]);
    Fixture {
        app,
        texts,
        values,
        buttons,
        layouts,
    }
}

/// Median wall time (µs) of `RUNS` ticks after `step(i)` and the layout passes per tick.
fn measure(
    f: &mut Fixture,
    mut step: impl FnMut(usize, &mut Fixture) -> Vec<Event>,
) -> (u128, f32) {
    let before = f.layouts.get();
    let mut samples = Vec::with_capacity(RUNS);
    for i in 0..RUNS {
        let events = step(i, f);
        let start = Instant::now();
        f.app.tick(&events);
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    let layouts = (f.layouts.get() - before) as f32 / RUNS as f32;
    (samples[RUNS / 2], layouts)
}

fn center(r: Rect) -> Point {
    Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
}

#[test]
#[ignore = "benchmark; run explicitly with --ignored --nocapture"]
fn bench_retained_tick() {
    std::println!("scenario                      n      median_us  layouts/tick");
    for n in [100usize, 1_000, 5_000] {
        let mut f = fixture(n);
        let mid = 1; // on screen: off-screen rows have zero height
        let report = |name: &str, (us, layouts): (u128, f32)| {
            std::println!("{name:<28} {n:>6} {us:>12} {layouts:>13.2}");
        };
        report(
            "S1 progress value",
            measure(&mut f, |i, f| {
                f.values[mid].set((i % 10) as f32 / 10.0);
                Vec::new()
            }),
        );
        report(
            "S2 text, same width",
            measure(&mut f, |i, f| {
                let tail = if i % 2 == 0 { "ba" } else { "ab" };
                f.texts[mid].set(format!("Row {mid:05} {tail}"));
                Vec::new()
            }),
        );
        report(
            "S3 text, new width",
            measure(&mut f, |i, f| {
                f.texts[mid].set(format!("Row {mid:05} {}", "W".repeat(i % 7)));
                Vec::new()
            }),
        );
        report(
            "S4 hover between buttons",
            measure(&mut f, |i, f| {
                let target = center(f.buttons[i % 2].get());
                alloc::vec![Event::MouseMove { pos: target }]
            }),
        );
        report(
            "S5 click (press+release)",
            measure(&mut f, |i, f| {
                let pos = center(f.buttons[i % 2].get());
                alloc::vec![
                    Event::MousePress {
                        pos,
                        button: MouseButton::Left
                    },
                    Event::MouseRelease {
                        pos,
                        button: MouseButton::Left
                    },
                ]
            }),
        );
    }
}

/// `n` rows like [`fixture`]'s inside a `ScrollArea`, scrolled every tick.
fn scroll_fixture(n: usize) -> Fixture {
    let mut rows: Vec<Box<dyn Node>> = Vec::with_capacity(n);
    for i in 0..n {
        rows.push(Box::new(
            crate::widgets::FlexBox::row()
                .hug()
                .with_children(alloc::vec![
                    Box::new(Text::new(format!("Row {i:05} ab"))) as Box<dyn Node>,
                    Box::new(Button::new("Go")),
                    Box::new(ProgressBar::new(0.25f32)),
                ]),
        ));
    }
    let layouts = Rc::new(Cell::new(0));
    let column = crate::widgets::FlexBox::column().hug().with_children(rows);
    let root = Spy {
        inner: crate::widgets::ScrollArea::new(column),
        bounds: Rc::new(Cell::new(Rect::ZERO)),
        layouts: layouts.clone(),
    };
    let target = BufferTarget::new(1280, 800);
    let mut app = App::new(root, Box::new(TargetRenderer::new(target)));
    app.tick(&[]);
    Fixture {
        app,
        texts: Vec::new(),
        values: Vec::new(),
        buttons: [
            Rc::new(Cell::new(Rect::ZERO)),
            Rc::new(Cell::new(Rect::ZERO)),
        ],
        layouts,
    }
}

#[test]
#[ignore = "benchmark; run explicitly with --ignored --nocapture"]
fn bench_scroll_tick() {
    std::println!("scenario                      n      median_us  layouts/tick");
    for n in [500usize, 5_000] {
        let mut f = scroll_fixture(n);
        let (us, layouts) = measure(&mut f, |i, _| {
            let delta_y = if i % 2 == 0 { -3.0 } else { 3.0 };
            alloc::vec![Event::Scroll {
                pos: Point::new(400.0, 400.0),
                delta_x: 0.0,
                delta_y,
                unit: crate::event::ScrollUnit::Lines,
            }]
        });
        std::println!(
            "{:<28} {n:>6} {us:>12} {layouts:>13.2}",
            "R1 scroll 3 lines"
        );
    }
}
