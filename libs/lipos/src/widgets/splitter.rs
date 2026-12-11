// SPDX-License-Identifier: MIT OR Apache-2.0
//! Splitter — two panes side by side (or one above the other) with a handle
//! between them that the user drags to share the room.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::platform::CursorIcon;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// The handle's thickness.
const HANDLE: f32 = 6.0;
/// How far an arrow key moves the handle.
const KEY_STEP: f32 = 8.0;

/// `first` and `second` sharing the splitter's room: `ratio` (0 to 1,
/// default 0.5) is the first pane's share. Dragging the handle, or the arrow
/// keys while it has the focus, change it; each pane keeps at least its
/// minimum. The splitter fills the room it gets.
pub struct Splitter {
    first: Box<dyn Node>,
    second: Box<dyn Node>,
    ratio: Value<f32>,
    vertical: bool,
    min_first: f32,
    min_second: f32,
    bounds: Rect,
    handle: Rect,
    dragging: Cell<bool>,
}

impl Splitter {
    /// `first` left of `second`, half each.
    pub fn new(first: impl IntoNode, second: impl IntoNode) -> Self {
        Self {
            first: first.into_node(),
            second: second.into_node(),
            ratio: Value::constant(0.5),
            vertical: false,
            min_first: 40.0,
            min_second: 40.0,
            bounds: Rect::ZERO,
            handle: Rect::ZERO,
            dragging: Cell::new(false),
        }
    }

    /// `first`'s share of the room, 0 to 1; a bound signal follows the user.
    pub fn ratio(mut self, ratio: impl Into<Value<f32>>) -> Self {
        self.ratio = ratio.into();
        self
    }

    /// `first` above `second`.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// The smallest size of each pane along the split (default 40 px).
    pub fn minimum(mut self, first: f32, second: f32) -> Self {
        self.min_first = first.max(0.0);
        self.min_second = second.max(0.0);
        self
    }

    /// (start, length) of the room the panes share.
    fn axis(&self) -> (f32, f32) {
        let b = self.bounds;
        let len = if self.vertical { b.h } else { b.w };
        let start = if self.vertical { b.y } else { b.x };
        (start, (len - HANDLE).max(0.0))
    }

    /// The first pane's size for `ratio`, kept between the minimums.
    fn first_size(&self, ratio: f32) -> f32 {
        let (_, room) = self.axis();
        let hi = (room - self.min_second).max(0.0);
        (room * ratio).clamp(self.min_first.min(hi), hi)
    }

    /// Set the first pane's size (in pixels) as the new ratio.
    fn set_first(&self, size: f32) {
        let (_, room) = self.axis();
        if room > 0.0 {
            let ratio = self.first_size(size / room) / room;
            if (ratio - *self.ratio.get()).abs() > f32::EPSILON {
                self.ratio.set(ratio);
            }
        }
    }
}

impl Node for Splitter {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = Size::new(
            if constraints.max.w.is_finite() {
                constraints.max.w
            } else {
                400.0
            },
            if constraints.max.h.is_finite() {
                constraints.max.h
            } else {
                300.0
            },
        );
        let o = constraints.origin;
        self.bounds = Rect::from_origin_size(o, size);
        let a = self.first_size(*self.ratio.get());
        let tight = |at: Point, s: Size| {
            let mut c = Constraints::new(at, s);
            c.min = s;
            c
        };
        if self.vertical {
            let b = size.h - a - HANDLE;
            self.first.layout(tight(o, Size::new(size.w, a)), cx);
            self.handle = Rect::new(o.x, o.y + a, size.w, HANDLE);
            let at = Point::new(o.x, o.y + a + HANDLE);
            self.second
                .layout(tight(at, Size::new(size.w, b.max(0.0))), cx);
        } else {
            let b = size.w - a - HANDLE;
            self.first.layout(tight(o, Size::new(a, size.h)), cx);
            self.handle = Rect::new(o.x + a, o.y, HANDLE, size.h);
            let at = Point::new(o.x + a + HANDLE, o.y);
            self.second
                .layout(tight(at, Size::new(b.max(0.0), size.h)), cx);
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.first.paint(cx);
        self.second.paint(cx);
        let h = self.handle;
        let line = if self.vertical {
            Rect::new(h.x, h.y + h.h * 0.5 - 0.5, h.w, 1.0)
        } else {
            Rect::new(h.x + h.w * 0.5 - 0.5, h.y, 1.0, h.h)
        };
        let color = if self.dragging.get() {
            cx.theme.accent()
        } else {
            cx.theme.divider()
        };
        cx.canvas.fill_rect(line, color);
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn children_focusable(&self) -> bool {
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let along = |p: Point| if self.vertical { p.y } else { p.x };
        let (start, _) = self.axis();
        let cursor = if self.vertical {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        };
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.handle.contains(*pos) => {
                self.dragging.set(true);
                cx.repaint(self.handle);
                return true;
            }
            Event::MouseMove { pos } if self.dragging.get() => {
                cx.set_cursor(cursor);
                self.set_first(along(*pos) - start - HANDLE * 0.5);
                return true;
            }
            Event::MouseMove { pos } if self.handle.contains(*pos) => cx.set_cursor(cursor),
            Event::MouseRelease { .. } if self.dragging.replace(false) => {
                cx.repaint(self.handle);
                return true;
            }
            Event::KeyPress { key, .. } => {
                let now = self.first_size(*self.ratio.get());
                let by = match (key, self.vertical) {
                    (KeyCode::Left, false) | (KeyCode::Up, true) => -KEY_STEP,
                    (KeyCode::Right, false) | (KeyCode::Down, true) => KEY_STEP,
                    _ => return false,
                };
                self.set_first(now + by);
                return true;
            }
            _ => {}
        }
        // Children last-to-first, as containers do.
        let target = event.press_pos();
        for child in [&mut self.second, &mut self.first] {
            if target.is_some_and(|p| !child.bounds().contains(p)) {
                continue;
            }
            if child.event(event, cx) {
                return true;
            }
        }
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        alloc::vec![self
            .ratio
            .subscribe(move || region.borrow_mut().request_layout())]
    }

    fn child_count(&self) -> usize {
        2
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        match index {
            0 => Some(&*self.first),
            1 => Some(&*self.second),
            _ => None,
        }
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        match index {
            0 => Some(&mut *self.first),
            1 => Some(&mut *self.second),
            _ => None,
        }
    }
}
