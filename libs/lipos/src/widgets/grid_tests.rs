// SPDX-License-Identifier: MIT OR Apache-2.0
//! Grid, Stack, Align, GroupBox and Splitter: geometry and input.

use alloc::rc::Rc;
use core::cell::Cell;

use crate::event::{Event, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::prelude::*;
use crate::testing::Harness;

fn lay_out(node: &mut dyn Node, w: f32, h: f32) {
    let mut fonts = crate::font_context::FontContext::default();
    let mut cx = crate::layout::LayoutCx::new(&mut fonts);
    node.layout(Constraints::new(Point::ZERO, Size::new(w, h)), &mut cx);
}

fn bounds(node: &dyn Node, i: usize) -> Rect {
    node.child(i).unwrap().bounds()
}

#[test]
fn grid_columns_line_up_and_the_stretch_column_takes_the_rest() {
    let mut g = Grid::new()
        .gap(10.0)
        .stretch_column(1)
        .width(Length::Fill)
        .cell(0, 0, Space::new(40.0, 20.0))
        .cell(0, 1, Space::new(30.0, 20.0))
        .cell(1, 0, Space::new(70.0, 30.0))
        .cell(1, 1, Space::new(10.0, 10.0));
    lay_out(&mut g, 300.0, 200.0);
    let (a, b, c, d) = (bounds(&g, 0), bounds(&g, 1), bounds(&g, 2), bounds(&g, 3));
    assert_eq!(
        (a.x, a.w),
        (0.0, 70.0),
        "column 0 is its widest cell; cells fill it"
    );
    assert_eq!((b.x, b.w), (80.0, 220.0), "column 1 takes the rest of 300");
    assert_eq!(c.y, 30.0, "row 1 starts under row 0 (20) and the gap");
    assert_eq!(
        d.y,
        30.0 + 10.0,
        "a short cell is centred in its row (30 tall)"
    );
    assert_eq!(g.bounds().w, 300.0);
}

#[test]
fn a_cell_spanning_columns_covers_them_and_the_gap() {
    let mut g = Grid::new()
        .gap(4.0)
        .cell(0, 0, Space::new(50.0, 10.0))
        .cell(0, 1, Space::new(60.0, 10.0))
        .cell_spanning(1, 0, 1, 2, Space::new(20.0, 10.0));
    lay_out(&mut g, 400.0, 200.0);
    assert_eq!(bounds(&g, 2).w, 114.0);
    assert_eq!(
        g.bounds().w,
        114.0,
        "a shrinking grid is as wide as its columns"
    );
}

#[test]
fn stack_input_reaches_the_top_child_first_and_falls_through_empty_room() {
    let (low, high) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (l, hh) = (low.clone(), high.clone());
    let stack = Stack::new()
        .child(TouchArea::new(Space::new(100.0, 100.0)).on_tapped(move || l.set(l.get() + 1)))
        .child(
            Align::new(
                TouchArea::new(Space::new(20.0, 20.0)).on_tapped(move || hh.set(hh.get() + 1)),
            )
            .horizontal(AlignItems::End)
            .vertical(AlignItems::Start),
        );
    let mut h = Harness::new(stack, (200, 200));
    h.frame();
    h.click(90.0, 10.0);
    assert_eq!(
        (low.get(), high.get()),
        (0, 1),
        "the top-right child is on top"
    );
    h.click(10.0, 90.0);
    assert_eq!(
        (low.get(), high.get()),
        (1, 1),
        "elsewhere the press reaches the bottom child"
    );
}

#[test]
fn a_group_box_frames_its_child_under_the_title() {
    let mut g = GroupBox::new("Input", Space::new(100.0, 40.0));
    lay_out(&mut g, 300.0, 200.0);
    let child = bounds(&g, 0);
    let outer = g.bounds();
    assert!(
        child.x > outer.x && child.y > outer.y + 10.0,
        "{child:?} in {outer:?}"
    );
    assert!(child.x + child.w < outer.x + outer.w && child.y + child.h < outer.y + outer.h);
}

#[test]
fn a_splitter_drag_moves_the_handle_and_keeps_the_minimums() {
    let ratio = Signal::new(0.5_f32);
    let split = Splitter::new(Space::new(10.0, 10.0), Space::new(10.0, 10.0))
        .ratio(ratio.clone())
        .minimum(50.0, 80.0);
    let mut h = Harness::new(split, (306, 100));
    h.frame();
    // Room 300: the handle sits at 150..156.
    let press = |x| Event::MousePress {
        pos: Point::new(x, 50.0),
        button: MouseButton::Left,
    };
    let to = |x| Event::MouseMove {
        pos: Point::new(x, 50.0),
    };
    h.send(&[press(152.0), to(63.0)]);
    assert!((ratio.value() - 0.2).abs() < 1e-4, "{}", ratio.value());
    h.send(&[to(5.0)]);
    assert!((ratio.value() - 50.0 / 300.0).abs() < 1e-4, "first minimum");
    h.send(&[to(400.0)]);
    assert!(
        (ratio.value() - 220.0 / 300.0).abs() < 1e-4,
        "second minimum"
    );
    h.send(&[Event::MouseRelease {
        pos: Point::new(400.0, 50.0),
        button: MouseButton::Left,
    }]);
    h.frame();
    h.click(222.0, 50.0); // focus the handle
    h.press(KeyCode::Left);
    assert!(
        (ratio.value() - 212.0 / 300.0).abs() < 1e-4,
        "{}",
        ratio.value()
    );
}
