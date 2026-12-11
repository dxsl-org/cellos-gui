// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawing — free drawing that still lives in the widget tree.
//!
//! The app's paint callback draws into the canvas's bounds (clipped to them)
//! with the theme and fonts at hand; layout, event routing and partial repaint
//! work as for any other widget.

extern crate alloc;
use crate::canvas::Radii;
use alloc::{boxed::Box, vec::Vec};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

type Paint = Box<dyn Fn(&mut RenderCtx<'_>, Rect)>;
type Handler = Box<dyn FnMut(&Event, Rect, &EventCx<'_>) -> bool>;
/// Subscribes a repaint callback to one signal the drawing reads.
type Trigger = Box<dyn Fn(Box<dyn Fn()>) -> SubscriptionHandle>;

/// Widget whose content is painted by an app callback into its bounds.
pub struct Drawing {
    paint: Paint,
    on_event: Option<Handler>,
    triggers: Vec<Trigger>,
    width: Length,
    height: Length,
    bounds: Rect,
}

impl Drawing {
    /// A drawing filling both axes, painted by `paint` with the context and its screen-space bounds.
    pub fn new(paint: impl Fn(&mut RenderCtx<'_>, Rect) + 'static) -> Self {
        Self {
            paint: Box::new(paint),
            on_event: None,
            triggers: Vec::new(),
            width: Length::Fill,
            height: Length::Fill,
            bounds: Rect::ZERO,
        }
    }

    /// Width; by default the canvas fills the width it is offered.
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    /// Height; by default the canvas fills the height it is offered
    /// (none inside a scroll area, so give it one there).
    pub fn height(mut self, h: impl Into<Length>) -> Self {
        self.height = h.into();
        self
    }

    /// Handle input with the canvas's bounds at hand. Return `true` to consume
    /// the event; call `cx.repaint(bounds)` when the drawing changed.
    pub fn on_event(mut self, f: impl FnMut(&Event, Rect, &EventCx<'_>) -> bool + 'static) -> Self {
        self.on_event = Some(Box::new(f));
        self
    }

    /// Repaint the canvas whenever `signal` changes.
    pub fn redraw<T: 'static>(mut self, signal: &Signal<T>) -> Self {
        let signal = signal.clone();
        self.triggers
            .push(Box::new(move |repaint| signal.subscribe(repaint)));
        self
    }
}

impl Node for Drawing {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = constraints.constrain(Size {
            // Filling unbounded space draws nothing rather than forever.
            w: self.width.resolve(constraints.max.w, 0.0),
            h: self.height.resolve(constraints.max.h, 0.0),
        });
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        // Containers cull by bounds, so the drawing must stay inside them.
        cx.canvas.push_clip(self.bounds, Radii::ZERO);
        (self.paint)(cx, self.bounds);
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let bounds = self.bounds;
        self.on_event
            .as_mut()
            .is_some_and(|handler| handler(event, bounds, cx))
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds;
        self.triggers
            .iter()
            .map(|subscribe| {
                let region = region.clone();
                subscribe(Box::new(move || region.borrow_mut().mark(bounds)))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use alloc::{boxed::Box, rc::Rc};
    use core::cell::Cell;

    use super::Drawing;
    use crate::app_runner::App;
    use crate::renderer::TargetRenderer;
    use crate::signal::Signal;
    use crate::target::BufferTarget;

    fn counting(paints: &Rc<Cell<u32>>) -> Drawing {
        let paints = Rc::clone(paints);
        Drawing::new(move |_, _| paints.set(paints.get() + 1)).height(10.0)
    }

    #[test]
    fn a_redraw_signal_repaints_only_its_canvas() {
        let data = Signal::new(0u8);
        let (watched, other) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let root = crate::column![counting(&watched).redraw(&data), counting(&other)];
        let mut app = App::new(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(40, 40))),
        );
        app.tick(&[]);
        assert_eq!((watched.get(), other.get()), (1, 1));

        data.set(1);
        assert!(app.tick(&[]));
        assert_eq!((watched.get(), other.get()), (2, 1));
    }
}
