// SPDX-License-Identifier: MIT OR Apache-2.0
//! A self-drawn window frame: [`DragRegion`] (a title bar that moves the
//! window), [`ResizeBorder`] (edges that resize it) and [`TitleBarButtons`]
//! (minimize, maximize/restore, close). Each reports where it is through
//! [`Platform::set_chrome_regions`](crate::Platform::set_chrome_regions), so
//! a system that hit-tests frames itself (Windows: snapping, the snap layouts
//! flyout) treats them as its own; elsewhere they act through the platform's
//! window control.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use crate::dirty::{ChromePart, DirtyRegion};
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::platform::{CursorIcon, ResizeEdge, WindowState};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

mod buttons;
mod glyphs;
#[cfg(test)]
mod glyphs_tests;
pub use buttons::TitleBarButtons;

/// Toggle between maximized and restored.
fn toggle_maximized(cx: &EventCx<'_>) {
    let platform = cx.platform();
    let next = match platform.window_state() {
        WindowState::Maximized => WindowState::Restored,
        _ => WindowState::Maximized,
    };
    platform.set_window_state(next);
}

/// A title bar area: a press drags the window, a double click maximizes or
/// restores it. Its content gets events first (a press it takes does not
/// drag). On Windows the system handles the area itself (snapping too), so
/// put interactive widgets next to it rather than in it.
pub struct DragRegion {
    child: Box<dyn Node>,
    bounds: Rect,
}

impl DragRegion {
    /// `child` (the title bar's look and text) as a drag area.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            bounds: Rect::ZERO,
        }
    }
}

impl Node for DragRegion {
    fn layout(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let size = self.child.layout(c, cx);
        self.bounds = Rect::from_origin_size(c.origin, size);
        size
    }

    fn measure(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(c, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        self.child.translate(d)
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if self.child.event(event, cx) {
            return true;
        }
        match *event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.contains(pos) => {
                cx.platform().begin_window_drag();
                true
            }
            Event::DoubleClick { pos } if self.bounds.contains(pos) => {
                toggle_maximized(cx);
                true
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        region
            .borrow_mut()
            .report_chrome(ChromePart::Caption(self.bounds));
        Vec::new()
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

/// Edges that resize the window: around `child` (the whole window's
/// content), a band `width` pixels wide (corners twice as long) shows the
/// resize cursor and a press there resizes. Off while maximized.
pub struct ResizeBorder {
    child: Box<dyn Node>,
    width: f32,
    bounds: Rect,
}

impl ResizeBorder {
    /// Resize edges 6 pixels wide around `child`.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            width: 6.0,
            bounds: Rect::ZERO,
        }
    }

    /// Band width in pixels.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(0.0);
        self
    }

    /// The edge or corner under `p`, if it is in the band.
    pub(crate) fn edge_at(&self, p: Point) -> Option<ResizeEdge> {
        let b = self.bounds;
        if !b.contains(p) {
            return None;
        }
        let (w, corner) = (self.width, self.width * 2.0);
        let (left, right) = (p.x < b.x + w, p.x >= b.x + b.w - w);
        let (top, bottom) = (p.y < b.y + w, p.y >= b.y + b.h - w);
        let (near_left, near_right) = (p.x < b.x + corner, p.x >= b.x + b.w - corner);
        let (near_top, near_bottom) = (p.y < b.y + corner, p.y >= b.y + b.h - corner);
        Some(match () {
            _ if (top && near_left) || (left && near_top) => ResizeEdge::NorthWest,
            _ if (top && near_right) || (right && near_top) => ResizeEdge::NorthEast,
            _ if (bottom && near_left) || (left && near_bottom) => ResizeEdge::SouthWest,
            _ if (bottom && near_right) || (right && near_bottom) => ResizeEdge::SouthEast,
            _ if top => ResizeEdge::North,
            _ if bottom => ResizeEdge::South,
            _ if left => ResizeEdge::West,
            _ if right => ResizeEdge::East,
            _ => return None,
        })
    }
}

/// The cursor over `edge`.
fn cursor(edge: ResizeEdge) -> CursorIcon {
    match edge {
        ResizeEdge::North | ResizeEdge::South => CursorIcon::ResizeVertical,
        ResizeEdge::East | ResizeEdge::West => CursorIcon::ResizeHorizontal,
        ResizeEdge::NorthWest | ResizeEdge::SouthEast => CursorIcon::ResizeNwse,
        _ => CursorIcon::ResizeNesw,
    }
}

impl Node for ResizeBorder {
    /// Fills the room it gets (the window), whatever its content's size.
    fn layout(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let content = self.child.layout(c, cx);
        let fill = |max: f32, own: f32| if max.is_finite() { max } else { own };
        let size = c.constrain(Size::new(
            fill(c.max.w, content.w),
            fill(c.max.h, content.h),
        ));
        self.bounds = Rect::from_origin_size(c.origin, size);
        size
    }

    fn measure(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(c, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        self.child.translate(d)
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let edge = match *event {
            Event::MouseMove { pos }
            | Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => self.edge_at(pos),
            _ => None,
        };
        let edge = edge.filter(|_| cx.platform().window_state() != WindowState::Maximized);
        match (edge, event) {
            (Some(edge), Event::MouseMove { .. }) => {
                // The content sees the move (hover ends there), then the
                // resize cursor wins over any cursor it asked for.
                self.child.event(event, cx);
                cx.set_cursor(cursor(edge));
                false
            }
            (Some(edge), Event::MousePress { .. }) => {
                cx.platform().begin_window_resize(edge);
                true
            }
            _ => self.child.event(event, cx),
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        region
            .borrow_mut()
            .report_chrome(ChromePart::Border(self.width));
        Vec::new()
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
