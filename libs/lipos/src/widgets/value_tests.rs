// SPDX-License-Identifier: MIT OR Apache-2.0
//! Widget properties take constants, signals and computed values alike, and
//! the stacking macros build what their `FlexBox` spelling builds.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};

use crate::prelude::widget::*;

/// The first frame `root` draws on a 160 × 120 buffer.
pub(crate) fn frame(root: impl IntoNode) -> Vec<u8> {
    crate::testing::render(root, (160, 120))
}

#[test]
fn the_harness_delivers_clicks_and_shows_signal_changes() {
    let count = Signal::new(0);
    let c = count.clone();
    let mut ui = crate::testing::Harness::new(
        crate::column![
            Button::new("+").on_clicked(move || c.update(|n| *n += 1)),
            Text::new(count.map(|n| alloc::format!("{n}"))),
        ],
        (160, 120),
    );
    let zero = ui.frame();
    ui.click(8.0, 8.0);
    assert_eq!(*count.get(), 1);
    assert_ne!(ui.frame(), zero);
    let one = ui.frame();
    count.set(0);
    assert_ne!(
        ui.frame(),
        one,
        "a signal set outside the tree repaints on the next frame"
    );
}

#[test]
fn constants_signals_and_computed_values_render_alike() {
    let shared = Signal::new(String::from("Ready"));
    let source = Signal::new(3);
    assert_eq!(frame(Text::new("Ready")), frame(Text::new(&shared)));
    assert_eq!(
        frame(Text::new("Count: 3")),
        frame(Text::new(source.map(|n| alloc::format!("Count: {n}"))))
    );
    assert_eq!(
        frame(ProgressBar::new(0.4)),
        frame(ProgressBar::new(Signal::new(0.4f32)))
    );
    assert_eq!(
        frame(Checkbox::new(true).label("Wi-Fi")),
        frame(Checkbox::new(Signal::new(true)).label(Signal::new(String::from("Wi-Fi"))))
    );
}

#[test]
fn rich_text_and_markdown_take_constants_and_signals_alike() {
    let spans = alloc::vec![TextSpan::bold("Ready"), TextSpan::code("now")];
    assert_eq!(
        frame(RichText::new(spans.clone())),
        frame(RichText::new(Signal::new(spans)))
    );
    let doc = "# Title\n\nBody with `code`.";
    assert_ne!(frame(Markdown::new(doc)), frame(Text::new("")));
    assert_eq!(
        frame(Markdown::new(doc)),
        frame(Markdown::new(Signal::new(String::from(doc))))
    );
}

#[test]
fn column_and_row_take_widgets_and_boxed_nodes_alike() {
    let boxed: Box<dyn Node> = Box::new(Text::new("b"));
    let built = crate::column![Text::new("a"), crate::row![boxed, Space::new(4.0, 4.0)]].gap(6.0);
    let by_hand = crate::widgets::FlexBox::column()
        .hug()
        .with_children(alloc::vec![
            Box::new(Text::new("a")) as Box<dyn Node>,
            Box::new(
                crate::widgets::FlexBox::row()
                    .hug()
                    .with_children(alloc::vec![
                        Box::new(Text::new("b")) as Box<dyn Node>,
                        Box::new(Space::new(4.0, 4.0)),
                    ])
            ),
        ])
        .gap(6.0);
    assert_eq!(frame(built), frame(by_hand));
}

#[test]
fn a_computed_label_keeps_following_its_source() {
    let count = Signal::new(1);
    let label = Text::new(count.map(|n| alloc::format!("{n} items")));
    count.set(2);
    assert_eq!(&*label.text.get(), "2 items");
}

#[test]
fn a_flex_row_gives_a_growing_pane_room_beside_a_boxed_column() {
    // A `.lipos` component's `into_node()` is a `Box<dyn Node>`; a column fills
    // the width it is offered, so the pane beside it needs `flex_child`.
    let side = || crate::column![Text::new("A")].into_node();
    let with_pane = FlexBox::row()
        .child(side())
        .flex_child(ScrollArea::new(Markdown::new("Hello")), 1.0);
    assert_ne!(frame(with_pane), frame(FlexBox::row().child(side())));
}

#[test]
fn a_row_in_a_column_is_as_tall_as_its_content() {
    // The widget below a one-line row sits where it would below the line itself.
    assert_eq!(
        frame(crate::column![
            crate::row![Text::new("a")],
            Text::new("below")
        ]),
        frame(crate::column![Text::new("a"), Text::new("below")])
    );
}
