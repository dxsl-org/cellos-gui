// SPDX-License-Identifier: MIT OR Apache-2.0
//! The layout contract: unbounded axes, single-pass FlexBox, `Length`.
extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec};
use core::cell::Cell;

use crate::font_context::FontContext;
use crate::layout::{Constraints, LayoutCx, Length, Point, Rect, Size, UNBOUNDED};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;
use crate::widgets::{
    divider::Divider, list_view::ListView, AlignItems, FlexBox, Justify, ScrollArea,
};
use crate::widgets::{Checkbox, ProgressBar, Slider, Space, TextEdit};
use crate::IntoNode;

fn lay(node: &mut dyn Node, max: Size) -> Size {
    let mut font = FontContext::default();
    node.layout(
        Constraints::new(Point::ZERO, max),
        &mut LayoutCx::new(&mut font),
    )
}

#[test]
fn every_filling_widget_takes_a_finite_size_when_unbounded() {
    let unbounded = Size::new(UNBOUNDED, UNBOUNDED);
    let mut nodes: alloc::vec::Vec<Box<dyn Node>> = vec![
        TextEdit::new(Signal::new(alloc::string::String::new())).into_node(),
        Slider::new(Signal::new(0.5)).into_node(),
        Checkbox::new(Signal::new(false)).into_node(),
        ProgressBar::new(Signal::new(0.5)).into_node(),
        Box::new(Divider::horizontal()),
        Box::new(Divider::vertical()),
        Box::new(ListView::new(Signal::new(vec![
            alloc::string::String::from("a"),
        ]))),
        Box::new(FlexBox::row().child(Space::new(10.0, 10.0))),
        Box::new(FlexBox::column().child(Space::new(10.0, 10.0))),
        Box::new(ScrollArea::new(Space::new(10.0, 50.0).into_node())),
        Box::new(crate::widgets::drawing::Drawing::new(|_, _| {})),
    ];
    for node in &mut nodes {
        let size = lay(&mut **node, unbounded);
        assert!(
            size.w.is_finite() && size.h.is_finite(),
            "{size:?} for a widget given unbounded space"
        );
    }
}

#[test]
fn a_centred_flex_column_in_a_scroll_area_has_its_natural_height() {
    let column = FlexBox::column()
        .justify(Justify::Center)
        .child(Space::new(10.0, 20.0))
        .child(Space::new(10.0, 20.0));
    let mut area = ScrollArea::new(column);
    lay(&mut area, Size::new(200.0, 100.0));
    let column = area.child(0).unwrap();
    assert_eq!(column.bounds().h, 44.0, "two rows and one 4 px gap");
    let first = column.child(0).unwrap().bounds();
    assert_eq!(first.y, 0.0, "no free space to centre in");
}

/// A leaf that counts its `layout` and `measure` calls.
struct Counted(Rc<Cell<u32>>, Rect);

impl Node for Counted {
    fn layout(&mut self, c: Constraints, _cx: &mut LayoutCx<'_>) -> Size {
        self.0.set(self.0.get() + 1);
        self.1 = Rect::from_origin_size(c.origin, Size::new(10.0, 10.0));
        self.1.size()
    }
    fn bounds(&self) -> Rect {
        self.1
    }
    fn paint(&self, _cx: &mut RenderCtx<'_>) {}
    fn event(&mut self, _e: &crate::event::Event, _cx: &crate::event::EventCx<'_>) -> bool {
        false
    }
}

#[test]
fn nested_flex_boxes_size_each_leaf_a_bounded_number_of_times() {
    for depth in [2usize, 8] {
        let calls = Rc::new(Cell::new(0));
        let mut node: Box<dyn Node> = Box::new(Counted(calls.clone(), Rect::ZERO));
        for level in 0..depth {
            let flex = if level % 2 == 0 {
                FlexBox::row()
            } else {
                FlexBox::column()
            };
            node = Box::new(
                flex.align_items(AlignItems::Center)
                    .child(node)
                    .flex_child(Space::new(1.0, 1.0), 1.0),
            );
        }
        lay(&mut *node, Size::new(400.0, 400.0));
        // Each level measures a child at most twice (natural, then final) and
        // lays it out once; the old algorithm made ~3^depth calls.
        assert!(
            calls.get() as usize <= 3 * depth + 1,
            "{} leaf calls at depth {depth}",
            calls.get()
        );
    }
}

#[test]
fn nested_stacks_size_each_leaf_a_bounded_number_of_times() {
    let depth = 8;
    let calls = Rc::new(Cell::new(0));
    let mut node: Box<dyn Node> = Box::new(Counted(calls.clone(), Rect::ZERO));
    for level in 0..depth {
        node = if level % 2 == 0 {
            crate::row![node, Space::new(1.0, 1.0)].into_node()
        } else {
            crate::column![node, Space::new(1.0, 1.0)].into_node()
        };
    }
    lay(&mut *node, Size::new(400.0, 400.0));
    assert!(calls.get() <= 3 * depth + 1, "{} leaf calls", calls.get());
}

#[test]
fn length_resolves_against_bounded_and_unbounded_space() {
    assert_eq!(Length::Fill.resolve(300.0, 50.0), 300.0);
    assert_eq!(Length::Fill.resolve(UNBOUNDED, 50.0), 50.0);
    assert_eq!(Length::Shrink.resolve(30.0, 50.0), 30.0);
    assert_eq!(Length::Fixed(80.0).resolve(UNBOUNDED, 50.0), 80.0);
    let mut list =
        ListView::new(Signal::new(vec![alloc::string::String::from("a")])).height(Length::Fill);
    assert_eq!(lay(&mut list, Size::new(100.0, 333.0)).h, 333.0);
    let mut fixed = TextEdit::new(Signal::new(alloc::string::String::new())).width(90.0);
    assert_eq!(lay(&mut fixed, Size::new(400.0, 100.0)).w, 90.0);
}
