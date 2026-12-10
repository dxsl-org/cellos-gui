// SPDX-License-Identifier: MIT OR Apache-2.0
//! `When` — shows one child while a condition holds, and optionally another
//! while it does not. The condition is a [`Value<bool>`]: a change lays the
//! tree out again, so the shown branch follows it.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::build::IntoNode;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;

/// Asks for a layout once the condition no longer matches the shown branch.
struct BranchProbe {
    cond: WeakSignal<bool>,
    shown: Rc<Cell<bool>>,
}

impl Measure for BranchProbe {
    fn changed(&self, _font: &mut crate::font_context::FontContext) -> bool {
        self.cond
            .upgrade()
            .is_some_and(|cond| *cond.get() != self.shown.get())
    }
}

/// `then` while `cond` is true, `otherwise` (or nothing) while it is false.
///
/// With no `otherwise`, a false condition collapses the widget: a flex parent
/// gives it no slot and no gap.
pub struct When {
    cond: Value<bool>,
    then: Box<dyn Node>,
    otherwise: Option<Box<dyn Node>>,
    /// The branch the last layout used; paint and events follow it.
    shown: Rc<Cell<bool>>,
    bounds: Rect,
}

impl When {
    /// Show `then` while `cond` is true.
    pub fn new(cond: impl Into<Value<bool>>, then: impl IntoNode) -> Self {
        let cond = cond.into();
        let shown = Rc::new(Cell::new(*cond.get()));
        Self {
            cond,
            then: then.into_node(),
            otherwise: None,
            shown,
            bounds: Rect::ZERO,
        }
    }

    /// Show `node` while the condition is false.
    pub fn otherwise(mut self, node: impl IntoNode) -> Self {
        self.otherwise = Some(node.into_node());
        self
    }

    fn active(&self) -> Option<&dyn Node> {
        if self.shown.get() {
            Some(self.then.as_ref())
        } else {
            self.otherwise.as_deref()
        }
    }

    fn active_mut(&mut self) -> Option<&mut dyn Node> {
        if self.shown.get() {
            Some(self.then.as_mut())
        } else {
            self.otherwise.as_deref_mut()
        }
    }
}

impl Node for When {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.shown.set(*self.cond.get());
        let size = match self.active_mut() {
            Some(node) => node.layout(constraints, cx),
            None => Size::ZERO,
        };
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let node = if *self.cond.get() {
            Some(self.then.as_mut())
        } else {
            self.otherwise.as_deref_mut()
        };
        node.map_or(Size::ZERO, |node| node.measure(constraints, cx))
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        if let Some(node) = self.active() {
            node.paint(cx);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.active_mut().is_some_and(|node| node.event(event, cx))
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let rect = self.bounds;
        let probe: Rc<dyn Measure> = Rc::new(BranchProbe {
            cond: self.cond.downgrade(),
            shown: Rc::clone(&self.shown),
        });
        let handle = self.cond.subscribe(move || {
            region.borrow_mut().mark_measure(rect, Rc::clone(&probe));
        });
        alloc::vec![handle]
    }

    fn is_collapsed(&self) -> bool {
        self.otherwise.is_none() && !*self.cond.get()
    }

    fn child_count(&self) -> usize {
        usize::from(self.active().is_some())
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.active().filter(|_| index == 0)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.active_mut().filter(|_| index == 0)
    }
}

#[cfg(test)]
#[path = "when_tests.rs"]
mod tests;
