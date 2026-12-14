// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::*;
use crate::layout::Point;
use crate::testing::Harness;

/// A 0–100 spin box, step 5, at (0, 0); its field takes the focus.
fn harness(value: &Signal<i32>, seen: &Rc<RefCell<Vec<i32>>>) -> Harness {
    let s = seen.clone();
    let spin = SpinBox::new(value.clone())
        .minimum(0)
        .maximum(100)
        .step(5)
        .on_changed(move |v| s.borrow_mut().push(v));
    let mut h = Harness::new(spin, (300, 100));
    h.frame();
    h.click(10.0, 10.0);
    h
}

fn field_text(h: &mut Harness, value: &Signal<i32>) -> i32 {
    h.frame();
    *value.get()
}

#[test]
fn keys_buttons_and_the_wheel_step_and_clamp() {
    let (value, seen) = (Signal::new(50), Rc::new(RefCell::new(Vec::new())));
    let mut h = harness(&value, &seen);
    h.press(KeyCode::Up);
    assert_eq!(*value.get(), 55);
    h.press(KeyCode::PageUp);
    assert_eq!(*value.get(), 100, "ten steps, clamped");
    h.press(KeyCode::Up);
    assert_eq!(*value.get(), 100);
    h.send(&[Event::Scroll {
        pos: Point::new(10.0, 10.0),
        delta_x: 0.0,
        delta_y: -1.0,
        unit: crate::event::ScrollUnit::Lines,
    }]);
    assert_eq!(*value.get(), 95);
    // The − button sits right of the field, the + button at the right end.
    h.click(118.0, 10.0);
    assert_eq!(*value.get(), 100, "+");
    assert_eq!(*seen.borrow(), [55, 100, 95, 100]);
}

#[test]
fn typed_text_is_taken_when_it_fits_clamped_on_enter_and_put_back_when_it_is_not_a_number() {
    let (value, seen) = (Signal::new(50), Rc::new(RefCell::new(Vec::new())));
    let mut h = harness(&value, &seen);
    h.press(KeyCode::End);
    for _ in 0..2 {
        h.press(KeyCode::Backspace);
    }
    h.type_text("7");
    assert_eq!(field_text(&mut h, &value), 7, "7 fits: taken while typing");
    h.type_text("50\n");
    assert_eq!(*value.get(), 100, "750 is clamped on Enter");
    for _ in 0..3 {
        h.press(KeyCode::Backspace);
    }
    assert_eq!(*value.get(), 1, "\"10\" and \"1\" were taken on the way");
    h.type_text("abc\n");
    assert_eq!(*value.get(), 1, "not a number: the value stays");
    h.press(KeyCode::Down);
    assert_eq!(
        *value.get(),
        0,
        "and the field shows it again: 1 - 5, clamped"
    );
}

#[test]
fn a_value_set_from_outside_shows_in_the_field() {
    let (value, seen) = (Signal::new(50), Rc::new(RefCell::new(Vec::new())));
    let mut h = harness(&value, &seen);
    value.set(20);
    h.frame();
    h.press(KeyCode::Up);
    assert_eq!(*value.get(), 25);
    assert_eq!(*seen.borrow(), [25], "only the user's changes are reported");
}

/// The field's and the whole spin box's widths, laid out in `max_w`.
fn widths(spin: SpinBox, max_w: f32) -> (f32, f32) {
    let mut spin = spin;
    let mut font = crate::font_context::FontContext::default();
    let mut cx = crate::layout::LayoutCx::new(&mut font);
    let c = Constraints::new(Point::new(0.0, 0.0), Size::new(max_w, 100.0));
    let whole = spin.layout(c, &mut cx).w;
    let field = spin
        .child(0)
        .and_then(|row| row.child(0))
        .expect("the field");
    (field.bounds().w, whole)
}

#[test]
fn the_field_keeps_its_room_and_takes_what_a_set_width_leaves() {
    let (field, whole) = widths(SpinBox::new(Signal::new(7)), 400.0);
    assert_eq!(field, FIELD_MIN, "by default the field is its narrowest");
    assert!(whole < 400.0, "and the box hugs it: {whole}");
    let (wide, _) = widths(SpinBox::new(Signal::new(7)).width(whole + 50.0), 400.0);
    assert_eq!(wide, FIELD_MIN + 50.0, "a wider box widens the field");
}
