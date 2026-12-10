// SPDX-License-Identifier: MIT
//! `.lps` output is plain builder code: lipos-compiler's snapshots compile here as
//! ejected Rust and render exactly what the hand-written builder renders.

use alloc::string::String;

use super::tests::frame;
use crate::prelude::widget::*;

mod counter {
    include!("../../../tools/lipos-compiler/tests/snapshots/counter.rs");
}

mod widgets {
    use crate::prelude::widget::*;
    use alloc::{string::String, sync::Arc, vec::Vec};

    // The Rust functions `widgets.lps` names.
    pub(super) fn draw(_: &mut RenderCtx<'_>, _: Rect) {}
    pub(super) fn on_input(_: &Event, _: Rect, _: &EventCx<'_>) -> bool {
        false
    }
    pub(super) fn intro_spans() -> Vec<TextSpan> {
        alloc::vec![
            TextSpan::bold("Lipos"),
            TextSpan::plain(" builds UI three ways")
        ]
    }
    pub(super) fn rows() -> Vec<String> {
        alloc::vec![String::from("one"), String::from("two")]
    }
    pub(super) fn heights() -> Signal<Vec<f32>> {
        Signal::new(alloc::vec![20.0, 30.0, 20.0])
    }
    pub(super) fn selection() -> Signal<Option<usize>> {
        Signal::new(Some(1))
    }
    pub(super) fn pixels() -> Signal<Option<Arc<[u8]>>> {
        Signal::new(None)
    }

    include!("../../../tools/lipos-compiler/tests/snapshots/widgets.rs");
}

fn hand_written_counter(count: &Signal<i32>) -> impl IntoNode {
    let c = count.clone();
    crate::column![
        text(count.map(|n| alloc::format!("Count: {n}"))).color(Color::rgb(255, 255, 255)),
        button("Increment").on_click(move || c.update(|n| *n += 1)),
    ]
    .padding(16.0)
    .gap(8.0)
}

#[test]
fn ejected_counter_renders_like_the_hand_written_builder() {
    let ejected = counter::Counter::new();
    let count = Signal::new(0);
    assert_eq!(
        frame(counter::Counter::new()),
        frame(hand_written_counter(&count))
    );

    ejected.count.set(7);
    count.set(7);
    assert_eq!(frame(ejected), frame(hand_written_counter(&count)));
}

#[test]
fn ejected_properties_are_the_signals_the_widgets_show() {
    let before = frame(widgets::Widgets::new());
    let changed = widgets::Widgets::new();
    changed.name.set(String::from("changed"));
    changed.level.set(0.9);
    changed.enabled.set(false);
    changed.taps.set(3);
    assert_ne!(frame(changed), before);
}
