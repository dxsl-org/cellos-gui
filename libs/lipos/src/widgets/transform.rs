// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Transform` — draws its child moved, scaled, rotated or skewed.
//!
//! Its ancestors still clip and take presses by their laid-out bounds: keep
//! transformed content inside them (rotate or scale in place, slide inside
//! a clipped container), or it is drawn but not pressed out there.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::canvas::LayerStyle;
use crate::dirty::{DirtyRect, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::math::Affine;
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Draws `child` through an [`Affine`] transform about the child's center
/// (as CSS `transform-origin: center`). Layout is the child's, untouched;
/// drawing, hit testing, focus and repaints follow the transform. A move or
/// an even scale draws straight through; a rotation or skew draws through
/// an offscreen layer.
///
/// ```
/// use lipos::prelude::*;
/// use lipos::math::Affine;
/// use lipos::widgets::Transform;
///
/// let tilted = Transform::new(Button::new("Tilted")).transform(Affine::rotate(15.0));
/// # let _ = tilted;
/// ```
pub struct Transform {
    child: Box<dyn Node>,
    transform: Value<Affine>,
    /// The full transform (about the child's center) as last laid out,
    /// shared with the subtree's region to map its repaints.
    matrix: Rc<Cell<Affine>>,
    /// Where the child was drawn, for the repaint when the transform moves.
    drawn: Rc<Cell<Rect>>,
    /// The child's own bounds (untransformed), grown by how far its subtree
    /// paints past them (shadows): what the layer covers.
    child_bounds: Rc<Cell<Rect>>,
    /// The child's laid-out bounds, the transform's center.
    laid_out: Rc<Cell<Rect>>,
    /// How far the drawn box reaches past the laid-out child.
    overflow: Cell<f32>,
    /// The subtree's region, forwarding to the app's (events report to it).
    region: Option<DirtyRegion>,
}

/// `r` grown by `by` on every side.
fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by)
}

/// How far `outer` reaches past `inner` on its farthest side.
fn beyond(outer: Rect, inner: Rect) -> f32 {
    let sides = [
        inner.x - outer.x,
        inner.y - outer.y,
        outer.x + outer.w - (inner.x + inner.w),
        outer.y + outer.h - (inner.y + inner.h),
    ];
    sides.into_iter().fold(0.0, f32::max)
}

/// `t` about the center of `r`.
fn about_center(t: Affine, r: Rect) -> Affine {
    t.about(Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0))
}

impl Transform {
    /// `child`, untransformed until [`transform`](Self::transform).
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            transform: Value::constant(Affine::IDENTITY),
            matrix: Rc::new(Cell::new(Affine::IDENTITY)),
            drawn: Rc::new(Cell::new(Rect::ZERO)),
            child_bounds: Rc::new(Cell::new(Rect::ZERO)),
            laid_out: Rc::new(Cell::new(Rect::ZERO)),
            overflow: Cell::new(0.0),
            region: None,
        }
    }

    /// The transform, about the child's center: an `Affine`, or a
    /// `Signal<Affine>` to animate it (only the old and new areas repaint).
    pub fn transform(mut self, t: impl Into<Value<Affine>>) -> Self {
        self.transform = t.into();
        self
    }

    /// The full transform for the child's current bounds.
    fn refresh(&self) {
        let laid_out = self.child.bounds();
        self.laid_out.set(laid_out);
        let reach = crate::tree::paint_overflow(&*self.child);
        let painted = grown(laid_out, reach);
        self.child_bounds.set(painted);
        let m = about_center(*self.transform.get(), laid_out);
        self.matrix.set(m);
        let drawn = m.map_rect(painted);
        self.drawn.set(drawn);
        self.overflow.set(beyond(drawn, laid_out));
    }
}

impl Node for Transform {
    fn layout(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let size = self.child.layout(c, cx);
        self.refresh();
        size
    }

    fn measure(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(c, cx)
    }

    /// The bounding box of the transformed child (and what it paints past
    /// its bounds).
    fn bounds(&self) -> Rect {
        self.drawn.get()
    }

    fn paint_overflow(&self) -> f32 {
        self.overflow.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        let moved = self.child.translate(d);
        self.refresh();
        moved
    }

    fn transform(&self) -> Option<Affine> {
        Some(self.matrix.get()).filter(|m| !m.is_identity())
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let m = self.matrix.get();
        if m.is_identity() {
            return self.child.paint(cx);
        }
        let style = LayerStyle {
            opacity: 1.0,
            transform: m,
        };
        let RenderCtx {
            canvas,
            font,
            theme,
            cull_margin,
        } = cx;
        let child = &self.child;
        canvas.paint_layer(self.child_bounds.get(), &style, &mut |canvas| {
            let mut sub = RenderCtx {
                canvas,
                font,
                theme: *theme,
                cull_margin: *cull_margin,
            };
            child.paint(&mut sub);
        });
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let sub = match &self.region {
            Some(region) => cx.with_region(region),
            None => cx.with_region(cx.region()),
        };
        match (event.pointer_pos(), Node::transform(self)) {
            (Some(_), Some(m)) => {
                let Some(inv) = m.invert() else {
                    return false;
                };
                let local = event.with_positions(|p| inv.map_point(p), 1.0);
                self.child.event(&local, &sub)
            }
            _ => self.child.event(event, &sub),
        }
    }

    fn child_region(&self, region: &DirtyRegion) -> Option<DirtyRegion> {
        let matrix = Rc::clone(&self.matrix);
        Some(DirtyRect::forwarding(Rc::clone(region), move |r| {
            matrix.get().map_rect(r)
        }))
    }

    /// The app subscribes the child with [`child_region`](Node::child_region).
    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.region = self.child_region(&region);
        let mut handles = Vec::new();
        // A new transform repaints where the child was and where it goes.
        let (value, matrix, drawn, painted) = (
            self.transform.downgrade(),
            Rc::clone(&self.matrix),
            Rc::clone(&self.drawn),
            Rc::clone(&self.child_bounds),
        );
        let laid_out = Rc::clone(&self.laid_out);
        handles.push(self.transform.subscribe(move || {
            let Some(value) = value.upgrade() else { return };
            let laid_out = laid_out.get();
            let m = about_center(*value.get(), laid_out);
            let new = m.map_rect(painted.get());
            matrix.set(m);
            let mut region = region.borrow_mut();
            region.mark(drawn.replace(new));
            region.mark(new);
            region.grow_overflow(beyond(new, laid_out));
        }));
        handles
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
