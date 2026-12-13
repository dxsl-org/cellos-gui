// SPDX-License-Identifier: MIT OR Apache-2.0
//! TouchArea — transparent hit-zone for raw gesture capture.
//!
//! Wraps a child widget and intercepts pointer/touch events before they
//! reach the child: taps, drags, secondary (right) clicks, double clicks and
//! the wheel, plus whether the pointer is over it.

extern crate alloc;
use alloc::boxed::Box;
use core::cell::Cell;

use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::platform::CursorIcon;
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;

/// Pixel distance below which a press-release sequence counts as a tap.
const TAP_THRESHOLD: f32 = 8.0;

/// Transparent gesture layer wrapping a child widget.
///
/// Presses it has a handler for are captured; anything else reaches the
/// child. Points it reports are relative to its top-left corner.
pub struct TouchArea {
    child: Box<dyn Node>,
    on_tap: Option<Box<dyn Fn()>>,
    on_drag: Option<Box<dyn Fn(Point)>>, // delta from press point
    on_secondary: Option<Box<dyn Fn(Point)>>,
    on_double: Option<Box<dyn Fn()>>,
    on_scroll: Option<Box<dyn Fn(f32, f32)>>,
    hovered: Option<Signal<bool>>,
    cursor: Option<CursorIcon>,
    press_pos: Cell<Option<Point>>,
    secondary_pos: Cell<Option<Point>>,
}

impl TouchArea {
    /// A gesture layer around `child` with no handlers.
    pub fn new(child: impl crate::node::IntoNode) -> Self {
        Self {
            child: child.into_node(),
            on_tap: None,
            on_drag: None,
            on_secondary: None,
            on_double: None,
            on_scroll: None,
            hovered: None,
            cursor: None,
            press_pos: Cell::new(None),
            secondary_pos: Cell::new(None),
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

    /// Fire `f(at)` on a secondary (right) click: press and release inside,
    /// close together. `at` is the release point, relative to the area.
    pub fn on_secondary_tapped(mut self, f: impl Fn(Point) + 'static) -> Self {
        self.on_secondary = Some(Box::new(f));
        self
    }

    /// Fire `f` on a double click inside the area (the first click is still
    /// a tap).
    pub fn on_double_tapped(mut self, f: impl Fn() + 'static) -> Self {
        self.on_double = Some(Box::new(f));
        self
    }

    /// Fire `f(dx, dy)` for wheel or touchpad scrolling over the area, in
    /// lines (positive `dy` scrolls up); the child then sees no wheel.
    pub fn on_scrolled(mut self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.on_scroll = Some(Box::new(f));
        self
    }

    /// Keep `hovered` true while the mouse pointer is over the area.
    pub fn has_hover(mut self, hovered: Signal<bool>) -> Self {
        self.hovered = Some(hovered);
        self
    }

    /// Show `cursor` while the mouse pointer is over the area.
    pub fn mouse_cursor(mut self, cursor: CursorIcon) -> Self {
        self.cursor = Some(cursor);
        self
    }

    fn local(&self, pos: Point) -> Point {
        let b = self.child.bounds();
        Point::new(pos.x - b.x, pos.y - b.y)
    }

    fn begin(&self, pos: Point) -> bool {
        let inside = self.child.bounds().contains(pos);
        if inside && (self.on_tap.is_some() || self.on_drag.is_some()) {
            self.press_pos.set(Some(pos));
            return true;
        }
        false
    }

    /// A drag in progress takes the move; `false` when there is none.
    fn drag(&self, pos: Point) -> bool {
        let Some(start) = self.press_pos.get() else {
            return false;
        };
        if let Some(cb) = &self.on_drag {
            cb(Point::new(pos.x - start.x, pos.y - start.y));
        }
        true
    }

    fn end(&self, pos: Point) -> bool {
        let Some(start) = self.press_pos.take() else {
            return false;
        };
        if close(start, pos) {
            if let Some(cb) = &self.on_tap {
                cb();
            }
        }
        true
    }

    fn hover(&self, pos: Point, cx: &EventCx<'_>) {
        let inside = self.child.bounds().contains(pos);
        if let Some(h) = &self.hovered {
            if *h.get() != inside {
                h.set(inside);
            }
        }
        if let (true, Some(cursor)) = (inside, self.cursor) {
            cx.set_cursor(cursor);
        }
    }
}

/// Squared distance — `f32::sqrt` is not available in `no_std`.
fn close(a: Point, b: Point) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    dx * dx + dy * dy < TAP_THRESHOLD * TAP_THRESHOLD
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
    fn paints_over_children(&self) -> bool {
        false
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        crate::node::translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let bounds = self.child.bounds();
        let handled = match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, finger_id: 0 } => self.begin(*pos),
            Event::MouseMove { pos } => {
                self.hover(*pos, cx);
                self.drag(*pos)
            }
            Event::TouchMove { pos, finger_id: 0 } => self.drag(*pos),
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchEnd { pos, finger_id: 0 } => self.end(*pos),
            Event::MousePress {
                pos,
                button: MouseButton::Right,
            } if self.on_secondary.is_some() && bounds.contains(*pos) => {
                self.secondary_pos.set(Some(*pos));
                true
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Right,
            } => match (self.secondary_pos.take(), &self.on_secondary) {
                (Some(start), Some(cb)) => {
                    if bounds.contains(*pos) && close(start, *pos) {
                        cb(self.local(*pos));
                    }
                    true
                }
                _ => false,
            },
            Event::DoubleClick { pos } if self.on_double.is_some() && bounds.contains(*pos) => {
                if let Some(cb) = &self.on_double {
                    cb();
                }
                true
            }
            Event::Scroll {
                pos,
                delta_x,
                delta_y,
                unit,
            } if self.on_scroll.is_some() && bounds.contains(*pos) => {
                if let Some(cb) = &self.on_scroll {
                    cb(unit.to_lines(*delta_x), unit.to_lines(*delta_y));
                }
                true
            }
            _ => false,
        };
        // What the area did not take reaches the child, moves included, so
        // the child's own hover keeps working.
        handled || self.child.event(event, cx)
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

#[cfg(test)]
#[path = "touch_area_tests.rs"]
mod tests;
