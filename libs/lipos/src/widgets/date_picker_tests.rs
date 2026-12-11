// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::*;
use crate::testing::Harness;

fn d(year: i32, month: i32, day: i32) -> Date {
    Date { year, month, day }
}

fn harness(picker: DatePicker) -> Harness {
    let root = crate::column![picker, crate::widgets::Space::new(260.0, 300.0)];
    let mut h = Harness::new(root, (300, 360));
    h.frame();
    h.click(20.0, 10.0);
    h.frame();
    h
}

#[test]
fn keys_move_across_months_and_enter_picks() {
    let value = Signal::new(d(2024, 1, 31));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let mut h =
        harness(DatePicker::new(value.clone()).on_accepted(move |d| s.borrow_mut().push(d)));
    h.press(KeyCode::Right);
    h.press(KeyCode::Down);
    h.press(KeyCode::PageDown);
    h.press(KeyCode::Enter);
    assert_eq!(*value.get(), d(2024, 3, 8));
    assert_eq!(*seen.borrow(), [d(2024, 3, 8)]);
    h.press(KeyCode::Enter);
    h.press(KeyCode::Left);
    h.press(KeyCode::Escape);
    h.press(KeyCode::Enter);
    h.press(KeyCode::Up);
    h.press(KeyCode::Enter);
    assert_eq!(*value.get(), d(2024, 3, 1), "Escape dropped the move");
}

#[test]
fn the_range_holds_the_keys_and_an_invalid_value_opens_on_today() {
    let value = Signal::new(d(2024, 2, 30));
    let mut h = harness(
        DatePicker::new(value.clone())
            .today(d(2024, 1, 12))
            .minimum(d(2024, 1, 10))
            .maximum(d(2024, 1, 20)),
    );
    h.press(KeyCode::PageUp);
    h.press(KeyCode::Enter);
    assert_eq!(*value.get(), d(2024, 1, 10));
    h.press(KeyCode::Enter);
    h.press(KeyCode::PageDown);
    h.press(KeyCode::Enter);
    assert_eq!(*value.get(), d(2024, 1, 20));
}
