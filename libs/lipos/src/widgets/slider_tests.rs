// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::*;
use crate::signal::Signal;
use crate::testing::Harness;

/// A 216×24 slider at (0, 0): its track runs from x = 8 to x = 208.
fn harness(slider: Slider) -> Harness {
    let mut h = Harness::new(slider.width(Length::Fixed(216.0)), (300, 100));
    h.frame();
    h
}

#[test]
fn a_click_on_the_track_snaps_to_the_step_inside_the_range() {
    let v = Signal::new(0.0_f32);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let slider = Slider::new(v.clone())
        .minimum(10.0)
        .maximum(20.0)
        .step(2.5)
        .on_changed(move |x| s.borrow_mut().push(x));
    let mut h = harness(slider);
    h.click(8.0 + 200.0 * 0.6, 10.0); // 16
    assert_eq!(v.value(), 15.0, "16 snaps to the nearest step, 15");
    h.click(0.0, 10.0);
    assert_eq!(v.value(), 10.0, "left of the track is the minimum");
    h.click(250.0, 10.0);
    assert_eq!(v.value(), 10.0, "outside the slider: no change");
    assert_eq!(*seen.borrow(), [15.0, 10.0]);
}

#[test]
fn keys_move_by_a_step_and_stop_at_the_ends() {
    let v = Signal::new(5.0_f32);
    let mut h = harness(Slider::new(v.clone()).minimum(0.0).maximum(10.0).step(1.0));
    h.click(8.0 + 100.0, 10.0); // focus it; value 5
    h.press(KeyCode::Right);
    assert_eq!(v.value(), 6.0);
    h.press(KeyCode::PageUp);
    assert_eq!(v.value(), 10.0, "ten steps up, clamped");
    h.press(KeyCode::Home);
    assert_eq!(v.value(), 0.0);
    h.press(KeyCode::Down);
    assert_eq!(v.value(), 0.0);
    h.press(KeyCode::End);
    assert_eq!(v.value(), 10.0);
}

#[test]
fn without_a_step_keys_move_a_hundredth_of_the_range() {
    let v = Signal::new(0.5_f32);
    let mut h = harness(Slider::new(v.clone()));
    h.click(8.0 + 100.0, 10.0);
    h.press(KeyCode::Left);
    assert!((v.value() - 0.49).abs() < 1e-6, "{}", v.value());
}

#[test]
fn a_vertical_slider_grows_upwards() {
    let v = Signal::new(0.0_f32);
    let slider = Slider::new(v.clone())
        .vertical()
        .height(Length::Fixed(116.0));
    let mut h = Harness::new(slider, (100, 200));
    h.frame();
    // Track from y = 8 (maximum) to y = 108 (minimum).
    h.click(12.0, 8.0 + 25.0);
    assert!((v.value() - 0.75).abs() < 1e-6, "{}", v.value());
    h.send(&[
        Event::MousePress {
            pos: Point::new(12.0, 100.0),
            button: MouseButton::Left,
        },
        Event::MouseMove {
            pos: Point::new(40.0, 0.0),
        },
    ]);
    assert_eq!(v.value(), 1.0, "a drag past the top is the maximum");
}
