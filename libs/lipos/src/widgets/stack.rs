// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Stack` — children on top of each other — and `Align`, which places its
//! child at an edge, a corner or the centre of the room it gets.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::widgets::AlignItems;

/// Children drawn over each other in order, the last on top, each given the
/// whole stack (an [`Align`] child places its own child in it). The stack is
/// as big as its biggest child unless `width`/`height` say otherwise. Input
/// reaches the top child under the pointer first.
///
/// ```
/// use lipos::prelude::*;
///
/// let badge = Stack::new()
///     .child(Card::new(Space::new(48.0, 48.0)))
///     .child(Align::new(Text::new("3")).horizontal(AlignItems::End).vertical(AlignItems::Start));
/// # let _ = badge;
/// ```
pub struct Stack {
    children: Vec<Box<dyn Node>>,
    width: Length,
    height: Length,
    bounds: Rect,
}

impl Default for Stack {
    fn default() -> Self {
        Self::new()
    }
}

impl Stack {
    /// An empty stack.
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
            width: Length::Shrink,
            height: Length::Shrink,
            bounds: Rect::ZERO,
        }
    }

    /// Put `child` on top.
    pub fn child(mut self, child: impl IntoNode) -> Self {
        self.children.push(child.into_node());
        self
    }

    /// The stack's width (default: its widest child's).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// The stack's height (default: its tallest child's).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

impl Node for Stack {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let probe = Constraints::new(Point::ZERO, constraints.max);
        let natural = self
            .children
            .iter_mut()
            .map(|c| c.measure(probe, cx))
            .fold(Size::ZERO, |a, s| Size::new(a.w.max(s.w), a.h.max(s.h)));
        let size = constraints.constrain(Size::new(
            self.width.resolve(constraints.max.w, natural.w),
            self.height.resolve(constraints.max.h, natural.h),
        ));
        for child in &mut self.children {
            child.layout(Constraints::new(constraints.origin, size), cx);
        }
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        crate::node::paint_children(self.children.iter().map(|c| &**c), cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        crate::node::event_children(self.children.iter_mut().map(|c| &mut **c), event, cx)
    }

    fn child_count(&self) -> usize {
        self.children.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.children.get(index).map(|c| &**c)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.children.get_mut(index).map(|c| &mut **c)
    }
}

/// Takes all the room it is given and places `child`, at its own size, at
/// the start, centre or end of it on each axis (`Stretch`: the whole axis).
/// Default: centred both ways.
pub struct Align {
    child: Box<dyn Node>,
    horizontal: AlignItems,
    vertical: AlignItems,
    bounds: Rect,
}

impl Align {
    /// `child`, centred.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            horizontal: AlignItems::Center,
            vertical: AlignItems::Center,
            bounds: Rect::ZERO,
        }
    }

    /// Where the child goes across.
    pub fn horizontal(mut self, align: AlignItems) -> Self {
        self.horizontal = align;
        self
    }

    /// Where the child goes down.
    pub fn vertical(mut self, align: AlignItems) -> Self {
        self.vertical = align;
        self
    }
}

/// The child's start and extent on one axis of `room` starting at `from`.
fn place(align: AlignItems, from: f32, room: f32, want: f32) -> (f32, f32) {
    let want = want.min(room);
    match align {
        AlignItems::Start => (from, want),
        AlignItems::End => (from + room - want, want),
        AlignItems::Center => (from + (room - want) * 0.5, want),
        AlignItems::Stretch => (from, room),
    }
}

impl Node for Align {
    /// Its child's size: a stack around it is as big as its other content.
    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let want = self
            .child
            .measure(Constraints::new(Point::ZERO, constraints.max), cx);
        let room = Size::new(
            if constraints.max.w.is_finite() {
                constraints.max.w
            } else {
                want.w
            },
            if constraints.max.h.is_finite() {
                constraints.max.h
            } else {
                want.h
            },
        );
        let o = constraints.origin;
        let (x, w) = place(self.horizontal, o.x, room.w, want.w);
        let (y, h) = place(self.vertical, o.y, room.h, want.h);
        let mut c = Constraints::new(Point::new(x, y), Size::new(w, h));
        c.min = Size::new(
            if self.horizontal == AlignItems::Stretch {
                w
            } else {
                0.0
            },
            if self.vertical == AlignItems::Stretch {
                h
            } else {
                0.0
            },
        );
        self.child.layout(c, cx);
        self.bounds = Rect::from_origin_size(o, room);
        room
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}
