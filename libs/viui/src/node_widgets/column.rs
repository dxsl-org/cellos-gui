// SPDX-License-Identifier: MIT
//! Column widget — stacks children vertically (vstack).

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{MeasureOrLayout, ViNode};
use crate::render_ctx::RenderCtx;

/// Vertical layout container.
///
/// Children are laid out top-to-bottom with `spacing` between them and
/// `padding` on all sides.
pub struct Column {
    pub children: Vec<Box<dyn ViNode>>,
    pub spacing: f32,
    pub padding: f32,
    bounds: Rect,
}

impl Column {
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

impl Column {
    /// Size the content; with `place`, also lay the children out and cache bounds.
    fn arrange(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let pad = self.padding;
        let sp = self.spacing;
        let mut y = constraints.origin.y + pad;
        let x = constraints.origin.x + pad;
        let inner_w = (constraints.max.w - 2.0 * pad).max(0.0);
        let mut used_h = pad;
        let mut content_w = 0.0f32;

        for child in &mut self.children {
            let avail_h = (constraints.max.h - used_h - pad).max(0.0);
            let child_size = child.measure_or_layout(
                place,
                Constraints::new(
                    Point::new(x, y),
                    Size {
                        w: inner_w,
                        h: avail_h,
                    },
                ),
                cx,
            );
            y += child_size.h + sp;
            used_h += child_size.h + sp;
            content_w = content_w.max(child_size.w);
        }

        if !self.children.is_empty() {
            used_h -= sp;
        }
        used_h += pad;

        // As wide as the widest child: a column of fixed-size widgets leaves
        // the rest of a row to its siblings; a filling child still fills.
        let size = constraints.constrain(Size {
            w: content_w + 2.0 * pad,
            h: used_h,
        });
        if place {
            self.bounds = Rect::from_origin_size(constraints.origin, size);
        }

        size
    }
}

impl ViNode for Column {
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
