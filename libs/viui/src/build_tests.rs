// SPDX-License-Identifier: MIT
//! The builder produces the same widgets, and pixels, as their constructors.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use crate::app_runner::ViApp;
use crate::prelude::*;
use crate::renderer::TargetRenderer;
use crate::target::BufferTarget;

/// Renders `root` once and returns the frame's bytes.
pub(super) fn frame(root: impl IntoNode) -> Vec<u8> {
    struct Capture(TargetRenderer<BufferTarget>, Rc<RefCell<Vec<u8>>>);
    impl crate::renderer::ViRenderer for Capture {
        fn render(&mut self, damage: Option<Rect>, draw: &mut dyn FnMut(&mut dyn ViCanvas)) {
            self.0.render(damage, draw);
            *self.1.borrow_mut() = self.0.target().pixels().to_vec();
        }
        fn size(&self) -> (u32, u32) {
            self.0.size()
        }
    }
    let pixels = Rc::new(RefCell::new(Vec::new()));
    let renderer = Capture(
        TargetRenderer::new(BufferTarget::new(160, 120)),
        Rc::clone(&pixels),
    );
    let mut app = ViApp::new(root.into_node(), Box::new(renderer));
    app.tick(&[]);
    let bytes = pixels.borrow().clone();
    bytes
}

#[test]
fn constants_signals_and_computed_values_render_alike() {
    let shared = Signal::new(String::from("Ready"));
    let source = Signal::new(3);
    assert_eq!(frame(text("Ready")), frame(text(&shared)));
    assert_eq!(
        frame(text("Count: 3")),
        frame(text(source.map(|n| alloc::format!("Count: {n}"))))
    );
    assert_eq!(frame(progress(0.4)), frame(progress(Signal::new(0.4f32))));
    assert_eq!(
        frame(checkbox(true).label("Wi-Fi")),
        frame(checkbox(Signal::new(true)).label(Signal::new(String::from("Wi-Fi"))))
    );
}

#[test]
fn rich_text_and_markdown_take_constants_and_signals_alike() {
    let spans = alloc::vec![TextSpan::bold("Ready"), TextSpan::code("now")];
    assert_eq!(
        frame(rich_text(spans.clone())),
        frame(rich_text(Signal::new(spans)))
    );
    let doc = "# Title\n\nBody with `code`.";
    assert_ne!(frame(markdown(doc)), frame(text("")));
    assert_eq!(
        frame(markdown(doc)),
        frame(markdown(Signal::new(String::from(doc))))
    );
}

#[test]
fn column_and_row_take_widgets_and_boxed_nodes_alike() {
    let boxed: Box<dyn ViNode> = Box::new(text("b"));
    let built = crate::column![text("a"), crate::row![boxed, space(4.0, 4.0)]].spacing(6.0);
    let by_hand = crate::node_widgets::column::Column::new(alloc::vec![
        Box::new(text("a")) as Box<dyn ViNode>,
        Box::new(crate::node_widgets::row::Row::new(alloc::vec![
            Box::new(text("b")) as Box<dyn ViNode>,
            Box::new(space(4.0, 4.0)),
        ])),
    ])
    .spacing(6.0);
    assert_eq!(frame(built), frame(by_hand));
}

#[test]
fn a_computed_label_keeps_following_its_source() {
    let count = Signal::new(1);
    let label = text(count.map(|n| alloc::format!("{n} items")));
    count.set(2);
    assert_eq!(&*label.text.get(), "2 items");
}

#[test]
fn a_flex_row_gives_a_growing_pane_room_beside_a_boxed_column() {
    // A `.vi` component's `into_node()` is a `Box<dyn ViNode>`; a column fills
    // the width it is offered, so the pane beside it needs `flex_child`.
    let side = || crate::column![text("A")].into_node();
    let with_pane = flex_row()
        .child(side())
        .flex_child(scroll(markdown("Hello")), 1.0);
    assert_ne!(frame(with_pane), frame(flex_row().child(side())));
}

#[test]
fn a_row_in_a_column_is_as_tall_as_its_content() {
    // The widget below a one-line row sits where it would below the line itself.
    assert_eq!(
        frame(crate::column![crate::row![text("a")], text("below")]),
        frame(crate::column![text("a"), text("below")])
    );
}
