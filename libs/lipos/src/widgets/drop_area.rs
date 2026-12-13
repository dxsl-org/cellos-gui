// SPDX-License-Identifier: MIT OR Apache-2.0
//! `DropArea` — a place to drop files on (a composer's attachments). When
//! the system does not say where a drag is, the first drop area in event
//! order (the topmost) takes it.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;

/// Called with the dropped files' paths.
type DropHandler = Box<dyn Fn(Vec<String>)>;

/// `child`, tinted while files are dragged over it; dropped files go to
/// [`on_drop`](Self::on_drop). The paths are untrusted strings: the app
/// decides what to read.
pub struct DropArea {
    child: Box<dyn Node>,
    on_drop: Option<DropHandler>,
    hovered: bool,
    bounds: Rect,
}

impl DropArea {
    /// A drop target around `child`.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            on_drop: None,
            hovered: false,
            bounds: Rect::ZERO,
        }
    }

    /// What dropped files do.
    pub fn on_drop(mut self, f: impl Fn(Vec<String>) + 'static) -> Self {
        self.on_drop = Some(Box::new(f));
        self
    }

    fn set_hovered(&mut self, on: bool, cx: &EventCx<'_>) {
        if self.hovered != on {
            self.hovered = on;
            cx.repaint(self.bounds);
        }
    }
}

impl Node for DropArea {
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

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
        if self.hovered {
            let theme = cx.theme;
            cx.canvas
                .fill_rect(self.bounds, theme.accent().with_alpha(48));
            let border = crate::canvas::Paint::from(theme.accent());
            let radii = theme.shape().panel();
            cx.canvas
                .stroke_round_rect(self.bounds, radii, 2.0, &border);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        // A drop target nested inside takes the files first.
        if self.child.event(event, cx) {
            self.set_hovered(false, cx);
            return true;
        }
        // Where the drag is, if known; else this target takes it if it is the
        // first in event order with a handler.
        let here = |pos: &Option<Point>| pos.is_none_or(|p| self.bounds.contains(p));
        match event {
            Event::FileHover { pos, .. } => {
                let inside = here(pos) && self.on_drop.is_some();
                self.set_hovered(inside, cx);
                inside
            }
            Event::FileDrop { pos, paths } if here(pos) => {
                self.set_hovered(false, cx);
                match &self.on_drop {
                    Some(f) => {
                        f(paths.clone());
                        true
                    }
                    None => false,
                }
            }
            Event::FileDrop { .. } | Event::FileHoverCancel => {
                self.set_hovered(false, cx);
                false
            }
            _ => false,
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
