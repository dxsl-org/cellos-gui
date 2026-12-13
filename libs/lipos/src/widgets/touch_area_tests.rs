// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::*;
use crate::platform::Platform;
use crate::testing::Harness;
use crate::widgets::{Button, Space};

fn pt(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

fn move_to(x: f32, y: f32) -> Event {
    Event::MouseMove { pos: pt(x, y) }
}

fn button(pos: Point, button: MouseButton, down: bool) -> Event {
    if down {
        Event::MousePress { pos, button }
    } else {
        Event::MouseRelease { pos, button }
    }
}

/// A 100×50 area at (0, 0) in a 200×100 window.
fn area() -> TouchArea {
    TouchArea::new(Space::new(100.0, 50.0))
}

#[test]
fn hover_follows_the_pointer_and_ends_when_it_leaves_the_window() {
    let hovered = Signal::new(false);
    let mut h = Harness::new(area().has_hover(hovered.clone()), (200, 100));
    h.frame();
    h.send(&[move_to(20.0, 20.0)]);
    assert!(*hovered.get());
    h.send(&[move_to(150.0, 20.0)]);
    assert!(!*hovered.get());
    h.send(&[move_to(20.0, 20.0), move_to(-1.0, -1.0)]);
    assert!(
        !*hovered.get(),
        "adapters report leaving the window as a move to (-1, -1)"
    );
}

#[test]
fn a_right_click_reports_where_it_was_relative_to_the_area() {
    let at = Rc::new(RefCell::new(Vec::new()));
    let seen = at.clone();
    let root = crate::column![
        Space::h(20.0),
        area().on_secondary_tapped(move |p| seen.borrow_mut().push((p.x, p.y))),
    ]
    .gap(0.0);
    let mut h2 = Harness::new(root, (300, 100));
    h2.frame();
    let (down, up) = (
        button(pt(30.0, 35.0), MouseButton::Right, true),
        button(pt(31.0, 36.0), MouseButton::Right, false),
    );
    h2.send(&[down, up]);
    assert_eq!(*at.borrow(), [(31.0, 16.0)]);
    // Dragged away before release: no tap.
    h2.send(&[
        button(pt(30.0, 35.0), MouseButton::Right, true),
        button(pt(90.0, 35.0), MouseButton::Right, false),
    ]);
    assert_eq!(at.borrow().len(), 1);
    // Outside the area: nothing.
    h2.send(&[
        button(pt(150.0, 35.0), MouseButton::Right, true),
        button(pt(150.0, 35.0), MouseButton::Right, false),
    ]);
    assert_eq!(at.borrow().len(), 1);
}

#[test]
fn a_double_click_fires_once_and_the_first_click_still_taps() {
    let taps = Rc::new(Cell::new(0));
    let doubles = Rc::new(Cell::new(0));
    let (t, d) = (taps.clone(), doubles.clone());
    let root = area()
        .on_tapped(move || t.set(t.get() + 1))
        .on_double_tapped(move || d.set(d.get() + 1));
    let mut h = Harness::new(root, (200, 100));
    h.frame();
    h.click(10.0, 10.0);
    h.click(11.0, 10.0);
    assert_eq!((taps.get(), doubles.get()), (2, 1));
    h.click(11.0, 10.0);
    h.advance(600);
    h.click(11.0, 10.0);
    assert_eq!(doubles.get(), 1, "too late for a double click");
}

#[test]
fn the_wheel_over_the_area_goes_to_its_handler() {
    let wheel = Rc::new(RefCell::new(Vec::new()));
    let seen = wheel.clone();
    let mut h = Harness::new(
        area().on_scrolled(move |dx, dy| seen.borrow_mut().push((dx, dy))),
        (200, 100),
    );
    h.frame();
    let scroll = |x| Event::Scroll {
        pos: pt(x, 10.0),
        delta_x: 0.0,
        delta_y: -2.0,
        unit: crate::event::ScrollUnit::Lines,
    };
    h.send(&[scroll(10.0), scroll(150.0)]);
    assert_eq!(*wheel.borrow(), [(0.0, -2.0)]);
}

#[test]
fn a_child_button_still_gets_clicks_and_hover_through_an_area_without_tap_handlers() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let hovered = Signal::new(false);
    let root = TouchArea::new(Button::new("Go").on_clicked(move || c.set(c.get() + 1)))
        .has_hover(hovered.clone())
        .on_secondary_tapped(|_| {});
    let mut h = Harness::new(root, (200, 100));
    h.frame();
    let before = h.frame();
    h.send(&[move_to(10.0, 10.0)]);
    assert!(*hovered.get());
    assert_ne!(h.frame(), before, "the button shows its hover");
    h.click(10.0, 10.0);
    assert_eq!(clicks.get(), 1);
}

struct Cursors(RefCell<Vec<CursorIcon>>);

impl Platform for Rc<Cursors> {
    fn clipboard_text(&self) -> Option<alloc::string::String> {
        None
    }
    fn set_clipboard_text(&self, _text: &str) {}
    fn set_text_input(&self, _area: Option<Rect>) {}
    fn set_cursor(&self, cursor: CursorIcon) {
        self.0.borrow_mut().push(cursor);
    }
}

#[test]
fn the_cursor_changes_over_the_area_and_back_once_each() {
    let cursors = Rc::new(Cursors(RefCell::new(Vec::new())));
    let mut h = Harness::new(area().mouse_cursor(CursorIcon::Pointer), (200, 100));
    h.app().set_platform(Box::new(cursors.clone()));
    h.frame();
    h.send(&[
        move_to(10.0, 10.0),
        move_to(20.0, 10.0),
        move_to(150.0, 10.0),
    ]);
    assert_eq!(
        *cursors.0.borrow(),
        [CursorIcon::Pointer, CursorIcon::Default]
    );
}
