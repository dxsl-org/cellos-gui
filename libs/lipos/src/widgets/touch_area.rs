// SPDX-License-Identifier: MIT OR Apache-2.0
//! TouchArea — transparent hit-zone for raw gesture capture.
//!
//! Wraps a child widget and intercepts pointer/touch events before they
//! reach the child. Fires `on_tapped` on short press-release, `on_dragged` on moves.

extern crate alloc;
use alloc::boxed::Box;
use core::cell::Cell;

use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;

/// Pixel distance below which a press-release sequence counts as a tap.
const TAP_THRESHOLD: f32 = 8.0;

/// Transparent gesture layer wrapping a child widget.
///
/// All pointer and touch events within bounds are captured; the child only
/// receives events that TouchArea does not consume.
pub struct TouchArea {
    child: Box<dyn Node>,
    on_tap: Option<Box<dyn Fn()>>,
    on_drag: Option<Box<dyn Fn(Point)>>, // delta from press point
    press_pos: Cell<Option<Point>>,
    last_pos: Cell<Point>,
}

impl TouchArea {
    /// A gesture layer around `child` with no tap or drag handler.
    pub fn new(child: impl crate::node::IntoNode) -> Self {
        Self {
            child: child.into_node(),
            on_tap: None,
            on_drag: None,
            press_pos: Cell::new(None),
            last_pos: Cell::new(Point::new(0.0, 0.0)),
        }
    }

    /// Fire `f` when a tap is recognized (short press-release, no drag).
    pub fn on_tapped(mut self, f: impl Fn() + 'static) -> Self {
        self.on_tap = Some(Box::new(f));
        self
    }

    /// Fire `f(delta)` continuously while dragging, where `delta` is movement
    /// from the initial press position.
    pub fn on_dragged(mut self, f: impl Fn(Point) + 'static) -> Self {
        self.on_drag = Some(Box::new(f));
        self
    }
}

impl Node for TouchArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let bounds = self.child.bounds();

        let handle_begin = |pos: Point| -> bool {
            if bounds.contains(pos) {
                self.press_pos.set(Some(pos));
                self.last_pos.set(pos);
                true
            } else {
                false
            }
        };

        let handle_move = |pos: Point| -> bool {
            if self.press_pos.get().is_some() {
                self.last_pos.set(pos);
                if let Some(start) = self.press_pos.get() {
                    let delta = Point::new(pos.x - start.x, pos.y - start.y);
                    if let Some(cb) = &self.on_drag {
                        cb(delta);
                    }
                }
                true
            } else {
                false
            }
        };

        let handle_end = |pos: Point| -> bool {
            if let Some(start) = self.press_pos.get() {
                self.press_pos.set(None);
                let dx = pos.x - start.x;
                let dy = pos.y - start.y;
                // Squared distance — avoids f32::sqrt() unavailable in no_std
                if dx * dx + dy * dy < TAP_THRESHOLD * TAP_THRESHOLD {
                    if let Some(cb) = &self.on_tap {
                        cb();
                    }
                }
                true
            } else {
                false
            }
        };

        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => handle_begin(*pos),
            Event::MouseMove { pos } => handle_move(*pos),
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => handle_end(*pos),
            Event::TouchBegin { pos, finger_id: 0 } => handle_begin(*pos),
            Event::TouchMove { pos, finger_id: 0 } => handle_move(*pos),
            Event::TouchEnd { pos, finger_id: 0 } => handle_end(*pos),
            // Pass remaining events to child
            other => self.child.event(other, cx),
        }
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
