// SPDX-License-Identifier: MIT OR Apache-2.0
//! `layout.lipos` written by hand with the Rust API: a form grid with spans,
//! a stack with an aligned badge, a group box and nested splitters.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::layout;

pub(crate) struct State {
    pub name: Signal<String>,
    pub split: Signal<f32>,
    pub saves: Signal<i32>,
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        name: Signal::new(String::from("Ann")),
        split: Signal::new(0.4),
        saves: Signal::new(0),
    };
    let save = Button::new("Save").on_clicked({
        let saves = s.saves.clone();
        move || saves.update(|n| *n += 1)
    });
    let form = Grid::new()
        .cell_spanning(0, 0, 1, 1, Text::new("Name"))
        .cell_spanning(0, 1, 1, 1, TextEdit::new(&s.name))
        .cell_spanning(1, 0, 2, 1, Text::new("Notes"))
        .cell_spanning(1, 1, 1, 1, Text::new("one"))
        .cell_spanning(2, 1, 1, 1, Text::new("two"))
        .cell_spanning(3, 0, 1, 2, save)
        .gap(6.0)
        .stretch_column(1)
        .width(Length::Fill);
    let badge = Stack::new()
        .child(
            Decoration::new(Space::new(60.0, 40.0))
                .background(Paint::from(Color::rgb(223, 230, 238))),
        )
        .child(
            Align::new(Text::new(s.saves.map(|n| format!("{n}"))))
                .horizontal(AlignItems::End)
                .vertical(AlignItems::Start),
        );
    let left = lipos::column![GroupBox::new("Profile", form), badge].gap(8.0);
    let right = Splitter::new(Text::new("Top"), Text::new("Bottom")).vertical();
    let root = Splitter::new(left, right).ratio(&s.split);
    (root, s)
}

fn state(s: &State) -> (String, f32, i32) {
    (s.name.value(), s.split.value(), s.saves.value())
}

#[test]
fn layout_matches_its_rust_twin() {
    let ejected = layout::Layout::new();
    let e = State {
        name: ejected.name.clone(),
        split: ejected.split.clone(),
        saves: ejected.saves.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        // Save, then drag the outer handle (at 0.4 of 300 - 6) to the right.
        Step::Click(40.0, 140.0),
        Step::Drag((120.0, 100.0), (180.0, 100.0)),
        Step::Press(KeyCode::Right),
        Step::Click(60.0, 30.0),
        Step::Type(" B"),
    ];
    steps.extend(sweep(300.0, 200.0));
    assert_twins(
        (300, 200),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    assert!(t.split.value() > 0.4, "{}", t.split.value());
}
