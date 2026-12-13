// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Transform`: drawing, hit testing, focus and repaints follow it.

extern crate alloc;
use alloc::rc::Rc;
use core::cell::Cell;

use super::{Button, FlexBox, Text, TouchArea, Transform};
use crate::event::KeyCode;
use crate::math::Affine;
use crate::signal::Signal;
use crate::testing::Harness;
use crate::IntoNode;

/// A 100 × 40 tap target at (50, 50) in a 200 × 140 window, counting taps,
/// drawn through `t`.
fn target(t: impl Into<crate::value::Value<Affine>>) -> (Rc<Cell<u32>>, Harness) {
    let taps = Rc::new(Cell::new(0));
    let c = Rc::clone(&taps);
    let area = TouchArea::new(Text::new("").width(100.0).height(40.0))
        .on_tapped(move || c.set(c.get() + 1));
    let root = FlexBox::column()
        .padding(50.0)
        .child(Transform::new(area).transform(t))
        .into_node();
    (taps, Harness::new(root, (200, 140)))
}

#[test]
fn click_hits_rotated_button_inside_rotated_bounds_only() {
    let (taps, mut h) = target(Affine::rotate(45.0));
    h.frame();
    // Inside the bounding box of the turned target, outside the target.
    h.click(56.0, 25.0);
    assert_eq!(
        taps.get(),
        0,
        "a corner of the bounding box is not the target"
    );
    // Its center, and a point of it that was outside before it turned.
    h.click(100.0, 70.0);
    h.click(100.0, 95.0);
    assert_eq!(taps.get(), 2);
}

#[test]
fn tab_focus_ring_follows_transform() {
    let frame = |t: Affine| {
        let b = Button::new("Go");
        let root = FlexBox::column()
            .padding(40.0)
            .child(Transform::new(b).transform(t))
            .into_node();
        let mut h = Harness::new(root, (260, 180));
        h.frame();
        h.press(KeyCode::Tab);
        h.frame()
    };
    let (plain, moved) = (
        frame(Affine::IDENTITY),
        frame(Affine::translate(30.0, 20.0)),
    );
    let unfocused = {
        let root = FlexBox::column()
            .padding(40.0)
            .child(Button::new("Go"))
            .into_node();
        Harness::new(root, (260, 180)).frame()
    };
    assert!(plain != unfocused, "a focus ring is drawn");
    // The button and its ring, moved together.
    let px = |f: &[u8], x: usize, y: usize| f[(y * 260 + x) * 4..][..4].to_vec();
    for y in 30..120 {
        for x in 30..200 {
            assert_eq!(
                px(&moved, x + 30, y + 20),
                px(&plain, x, y),
                "at ({x}, {y})"
            );
        }
    }
}

#[test]
fn transform_change_damages_old_and_new_aabb() {
    let t = Signal::new(Affine::IDENTITY);
    let (_, mut h) = target(&t);
    h.frame();
    h.take_damage();
    t.set(Affine::translate(40.0, 0.0));
    h.frame();
    let d = h.take_damage().expect("repainted");
    assert!(
        d.x <= 50 && d.x + d.w as i32 >= 190,
        "old and new places: {d:?}"
    );
    assert!(d.y <= 50 && d.y + d.h as i32 >= 90, "{d:?}");
}

#[test]
fn a_repaint_inside_lands_where_the_child_is_drawn() {
    let label = Signal::new(alloc::string::String::from("a"));
    let root = FlexBox::column()
        .child(
            Transform::new(Text::new(&label).width(40.0).height(20.0))
                .transform(Affine::translate(100.0, 50.0)),
        )
        .into_node();
    let mut h = Harness::new(root, (200, 100));
    h.frame();
    h.take_damage();
    label.set(alloc::string::String::from("b"));
    h.frame();
    let d = h.take_damage().expect("repainted");
    assert!(
        d.x >= 100 && d.y >= 50,
        "the text's drawn place, not its laid-out one: {d:?}"
    );
}

#[test]
fn a_rotated_child_is_drawn_turned() {
    // A 60 × 20 bar turned 90°: 20 wide and 60 tall, around the same center.
    let bar = super::Decoration::new(Text::new("").width(60.0).height(20.0))
        .background(crate::canvas::Color::rgb(255, 0, 0));
    let root = FlexBox::column()
        .padding(40.0)
        .child(Transform::new(bar).transform(Affine::rotate(90.0)))
        .into_node();
    let mut h = Harness::new(root, (140, 100));
    let f = h.frame();
    let red = |x: usize, y: usize| {
        let p = &f[(y * 140 + x) * 4..][..4];
        p[2] > 200 && p[1] < 60
    };
    assert!(red(70, 25) && red(70, 75), "the bar runs up and down");
    assert!(!red(45, 50) && !red(95, 50), "not across any more");
}

/// A text field drawn 100 px right and 40 down of where it is laid out,
/// inside a column filling the window (presses reach it there).
fn moved_field() -> Harness {
    let field = super::TextEdit::new(alloc::string::String::from("abcdef")).width(80.0);
    let root = FlexBox::column()
        .height(120.0)
        .child(Transform::new(field).transform(Affine::translate(100.0, 40.0)))
        .into_node();
    let mut h = Harness::new(root, (240, 120));
    h.frame();
    h.press(KeyCode::Tab);
    h.frame();
    h
}

#[test]
fn key_repaints_inside_land_where_the_field_is_drawn() {
    let mut h = moved_field();
    h.take_damage();
    h.press(KeyCode::Left);
    h.frame();
    let d = h.take_damage().expect("the caret moved");
    assert!(d.x >= 100 && d.y >= 40, "{d:?}");
}

#[test]
fn the_input_method_area_follows_the_transform() {
    let mut h = moved_field();
    let area = h.app().text_area().expect("a focused text field");
    assert!(area.x >= 100.0 && area.y >= 40.0, "{area:?}");
}

#[test]
fn moved_content_outside_its_parent_still_repaints() {
    let label = Signal::new(alloc::string::String::from("before"));
    let make = |label: &Signal<alloc::string::String>| {
        let moved = Transform::new(Text::new(label)).transform(Affine::translate(0.0, 60.0));
        FlexBox::column()
            .child(FlexBox::row().height(30.0).child(moved))
            .into_node()
    };
    let mut h = Harness::new(make(&label), (200, 120));
    h.frame();
    label.set(alloc::string::String::from("after!"));
    let partial = h.frame();
    let fresh = Harness::new(make(&label), (200, 120)).frame();
    assert!(partial == fresh, "the moved text was culled or left stale");
}

#[test]
fn the_focus_ring_follows_an_animated_transform() {
    let render = |t: &Signal<Affine>, change: Option<Affine>| {
        let root = FlexBox::column()
            .padding(30.0)
            .child(Transform::new(Button::new("Go")).transform(t))
            .into_node();
        let mut h = Harness::new(root, (200, 140));
        h.frame();
        h.press(KeyCode::Tab);
        h.frame();
        if let Some(c) = change {
            t.set(c);
        }
        h.frame()
    };
    let animated = render(
        &Signal::new(Affine::IDENTITY),
        Some(Affine::translate(40.0, 30.0)),
    );
    let still = render(&Signal::new(Affine::translate(40.0, 30.0)), None);
    assert!(
        animated == still,
        "the ring stayed behind, or its old pixels did"
    );
}

#[test]
fn a_turned_childs_shadow_is_not_cut_off() {
    let card = super::Decoration::new(Text::new("").width(60.0).height(30.0))
        .background(crate::canvas::Color::rgb(255, 255, 255))
        .drop_shadow_color(crate::canvas::Color::rgba(0, 0, 0, 200))
        .drop_shadow_blur(10.0);
    let root = FlexBox::column()
        .padding(40.0)
        .child(Transform::new(card).transform(Affine::rotate(5.0)))
        .into_node();
    let f = Harness::new(root, (160, 120)).frame();
    let bg = &f[..4];
    // Just past the turned box's bottom edge, inside the shadow.
    let below = &f[(76 * 160 + 70) * 4..][..4];
    assert!(
        below[0] + 8 < bg[0],
        "no shadow below the box: {below:?} vs {bg:?}"
    );
}

#[test]
fn half_pixel_moves_snap_to_whole_pixels() {
    let frame = |dx: f32| {
        let root = FlexBox::column()
            .child(Transform::new(Button::new("Go")).transform(Affine::translate(dx, 0.0)))
            .into_node();
        Harness::new(root, (120, 60)).frame()
    };
    assert!(frame(10.4) == frame(10.0));
}
