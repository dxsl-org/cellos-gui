// SPDX-License-Identifier: MIT
//! Row widget — stacks children horizontally (hstack).

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{MeasureOrLayout, ViNode};
use crate::render_ctx::RenderCtx;

/// Horizontal layout container.
///
/// Children are laid out left-to-right with `spacing` between them and
/// `padding` on all sides.
pub struct Row {
    pub children: Vec<Box<dyn ViNode>>,
    pub spacing: f32,
    pub padding: f32,
    bounds: Rect,
}

impl Row {
    pub fn new(children: Vec<Box<dyn ViNode>>) -> Self {
        Self {
            children,
            spacing: 4.0,
            padding: 0.0,
            bounds: Rect::ZERO,
        }
    }

    pub fn spacing(mut self, s: f32) -> Self {
        self.spacing = s;
        self
    }
    pub fn padding(mut self, p: f32) -> Self {
        self.padding = p;
        self
    }
}

impl Row {
    /// Size the content; with `place`, also lay the children out and cache bounds.
    fn arrange(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let pad = self.padding;
        let sp = self.spacing;
        let mut x = constraints.origin.x + pad;
        let y = constraints.origin.y + pad;
        let inner_h = (constraints.max.h - 2.0 * pad).max(0.0);
        let mut used_w = pad;
        let mut content_h = 0.0f32;

        for child in &mut self.children {
            let avail_w = (constraints.max.w - used_w - pad).max(0.0);
            let child_size = child.measure_or_layout(
                place,
                Constraints::new(
                    Point::new(x, y),
                    Size {
                        w: avail_w,
                        h: inner_h,
                    },
                ),
                cx,
            );
            x += child_size.w + sp;
            used_w += child_size.w + sp;
            content_h = content_h.max(child_size.h);
        }

        if !self.children.is_empty() {
            used_w -= sp;
        }
        used_w += pad;

        // As tall as the tallest child, so widgets below it in a column keep
        // their room; a filling child still fills.
        let size = constraints.constrain(Size {
            w: used_w,
            h: content_h + 2.0 * pad,
        });
        if place {
            self.bounds = Rect::from_origin_size(constraints.origin, size);
        }

        size
    }
}

impl ViNode for Row {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.arrange(constraints, cx, true)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.arrange(constraints, cx, false)
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        crate::node::paint_children(self.children.iter().map(|c| c.as_ref()), cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        crate::node::event_children(self.children.iter_mut().map(|c| c.as_mut()), event, cx)
    }

    fn child_count(&self) -> usize {
        self.children.len()
    }

    fn child(&self, index: usize) -> Option<&dyn ViNode> {
        self.children.get(index).map(|c| &**c)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn ViNode> {
        self.children
            .get_mut(index)
            .map(|c| &mut **c as &mut dyn ViNode)
    }
}
