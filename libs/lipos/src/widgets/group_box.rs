// SPDX-License-Identifier: MIT OR Apache-2.0
//! GroupBox — a titled frame around a group of related controls.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

const PAD: f32 = 10.0;
/// The title starts this far in from the frame's left edge.
const TITLE_X: f32 = 10.0;

/// `child` inside a rounded frame with `title` set into its top edge.
pub struct GroupBox {
    title: Value<String>,
    child: Box<dyn Node>,
    bounds: Rect,
    line_h: f32,
}

impl GroupBox {
    /// `child` framed under `title`.
    pub fn new(title: impl Into<Value<String>>, child: impl IntoNode) -> Self {
        Self {
            title: title.into(),
            child: child.into_node(),
            bounds: Rect::ZERO,
            line_h: 0.0,
        }
    }
}

impl Node for GroupBox {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.line_h = cx.font.line_height();
        let top = self.line_h + PAD * 0.5;
        let title_w = cx.font.measure(&self.title.get()) + TITLE_X * 2.0 + 8.0;
        let o = constraints.origin;
        let shrink = |v: f32, by: f32| (v - by).max(0.0);
        let mut inner = Constraints::new(
            Point::new(o.x + PAD, o.y + top),
            Size::new(
                shrink(constraints.max.w, PAD * 2.0),
                shrink(constraints.max.h, top + PAD),
            ),
        );
        inner.min = Size::new(
            shrink(constraints.min.w, PAD * 2.0),
            shrink(constraints.min.h, top + PAD),
        );
        let child = self.child.layout(inner, cx);
        let size = constraints.constrain(Size::new(
            (child.w + PAD * 2.0).max(title_w),
            child.h + top + PAD,
        ));
        self.bounds = Rect::from_origin_size(o, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        let half = self.line_h * 0.5;
        let frame = Rect::new(b.x, b.y + half, b.w, b.h - half);
        let theme = cx.theme;
        cx.canvas
            .stroke_round_rect(frame, Radii::all(6.0), 1.0, &Paint::from(theme.border()));
        let title = self.title.get();
        let w = cx.measure(&title);
        // The frame's line stops around the title.
        let gap = Rect::new(b.x + TITLE_X - 4.0, b.y + half - 1.0, w + 8.0, 3.0);
        cx.canvas.fill_rect(gap, theme.bg());
        cx.draw_text(
            Point::new(b.x + TITLE_X, b.y),
            &title,
            theme.text_secondary(),
        );
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        alloc::vec![self
            .title
            .subscribe(move || region.borrow_mut().request_layout())]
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
