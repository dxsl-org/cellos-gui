// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::string::String;

use crate::prelude::*;
use crate::testing::Harness;

const SIZE: (u32, u32) = (300, 160);

/// Two tabs: a text field on the first, a label on the second.
fn tabs(current: &Signal<i32>, field: &Signal<String>, changes: &Signal<i32>) -> TabWidget {
    let seen = changes.clone();
    TabWidget::new(current)
        .tab("General", TextEdit::new(field))
        .tab("About", Text::new("Version 1"))
        .on_changed(move |i| seen.update(|n| *n += 10 + i))
}

/// The title row is at the top; "About" starts after "General".
fn click_about(h: &mut Harness) {
    h.click(110.0, 15.0);
}

#[test]
fn clicking_a_title_shows_its_page_and_reports_it() {
    let (current, field, changes) = (Signal::new(0), Signal::new(String::new()), Signal::new(0));
    let mut h = Harness::new(tabs(&current, &field, &changes), SIZE);
    let first = h.frame();
    click_about(&mut h);
    assert_eq!((current.value(), changes.value()), (1, 11));
    assert_ne!(h.frame(), first, "the About page shows");
    click_about(&mut h);
    assert_eq!(
        changes.value(),
        11,
        "clicking the current tab changes nothing"
    );
}

#[test]
fn keys_on_the_title_row_move_between_tabs() {
    let (current, field, changes) = (Signal::new(0), Signal::new(String::new()), Signal::new(0));
    let mut h = Harness::new(tabs(&current, &field, &changes), SIZE);
    h.click(30.0, 15.0); // focus the row (General is already current)
    h.press(KeyCode::Right);
    assert_eq!(current.value(), 1);
    h.press(KeyCode::Right);
    assert_eq!(current.value(), 0, "wraps");
    h.press(KeyCode::End);
    assert_eq!(current.value(), 1);
    h.press(KeyCode::Home);
    assert_eq!(current.value(), 0);
}

#[test]
fn ctrl_tab_from_a_field_inside_switches_and_typed_text_survives() {
    let (current, field, changes) = (Signal::new(0), Signal::new(String::new()), Signal::new(0));
    let mut h = Harness::new(tabs(&current, &field, &changes), SIZE);
    h.click(50.0, 55.0); // the field on General
    h.type_text("Ann");
    let ctrl = Modifiers::new(false, true, false, false);
    h.press_with(KeyCode::Tab, ctrl);
    assert_eq!(current.value(), 1, "Ctrl+Tab goes to the next tab");
    let ctrl_shift = Modifiers::new(true, true, false, false);
    h.press_with(KeyCode::Tab, ctrl_shift);
    assert_eq!(current.value(), 0);
    assert_eq!(field.value(), "Ann", "the field kept its text");
}

#[test]
fn a_hidden_page_follows_its_signals_when_it_shows_again() {
    let label = Signal::new(String::from("one"));
    let current = Signal::new(1);
    let ui = TabWidget::new(&current)
        .tab("A", Text::new(&label))
        .tab("B", Text::new("other"));
    let mut h = Harness::new(ui, SIZE);
    let on_b = h.frame();
    label.set("two".into());
    assert_eq!(h.frame(), on_b, "a hidden page does not repaint");
    current.set(0);
    let a_two = h.frame();
    let mut fresh = Harness::new(
        TabWidget::new(0)
            .tab("A", Text::new("two"))
            .tab("B", Text::new("other")),
        SIZE,
    );
    assert_eq!(a_two, fresh.frame(), "it shows its current text");
}

#[test]
fn a_growing_tab_widget_gives_the_extra_height_to_the_page() {
    use crate::layout::{Constraints, LayoutCx, Point, Size};
    use crate::node::Node;
    let mut tabs = TabWidget::new(0).tab("A", Space::new(10.0, 10.0));
    let mut fonts = crate::font_context::FontContext::default();
    let mut cx = LayoutCx::new(&mut fonts);
    let tall = Constraints {
        origin: Point::ZERO,
        min: Size::new(200.0, 300.0),
        max: Size::new(200.0, 300.0),
    };
    tabs.layout(tall, &mut cx);
    let bar = Node::child(&tabs, 0).unwrap().bounds();
    assert!(bar.h < 60.0, "the title row keeps its height: {}", bar.h);
}
