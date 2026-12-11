// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::app_runner::App;
use crate::prelude::widget::*;
use crate::renderer::{Renderer, TargetRenderer};
use crate::target::BufferTarget;
use crate::widgets::value_tests::frame;
use crate::widgets::{Text, When};

/// An app whose every rendered frame is copied into the returned buffer.
fn live_app(root: impl IntoNode) -> (App, Rc<RefCell<Vec<u8>>>) {
    struct Capture(TargetRenderer<BufferTarget>, Rc<RefCell<Vec<u8>>>);
    impl Renderer for Capture {
        fn render(&mut self, damage: Option<Rect>, draw: &mut dyn FnMut(&mut dyn Canvas)) {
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
    let mut app = App::new(root.into_node(), Box::new(renderer));
    app.tick(&[]);
    (app, pixels)
}

#[test]
fn a_hidden_branch_takes_no_slot_and_appears_when_the_condition_turns_true() {
    let flag = Signal::new(false);
    let (mut app, pixels) = live_app(
        crate::column![
            Text::new("a"),
            When::new(&flag, Text::new("b")),
            Text::new("c")
        ]
        .gap(10.0),
    );
    assert_eq!(
        *pixels.borrow(),
        frame(crate::column![Text::new("a"), Text::new("c")].gap(10.0))
    );

    flag.set(true);
    app.tick(&[]);
    assert_eq!(
        *pixels.borrow(),
        frame(crate::column![Text::new("a"), Text::new("b"), Text::new("c")].gap(10.0))
    );
}

#[test]
fn otherwise_shows_while_the_condition_is_false() {
    let flag = Signal::new(true);
    let (mut app, pixels) = live_app(When::new(&flag, Text::new("on")).otherwise(Text::new("off")));
    assert_eq!(*pixels.borrow(), frame(Text::new("on")));

    flag.set(false);
    app.tick(&[]);
    assert_eq!(*pixels.borrow(), frame(Text::new("off")));
}
