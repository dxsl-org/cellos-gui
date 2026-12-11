// SPDX-License-Identifier: MIT OR Apache-2.0
//! Animate — runs animations while its child is in the tree.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};

use crate::animation::{Animated, Lerp};
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

/// Wraps `child` and runs the [`Animated`] values it shows: the app advances
/// them every tick while this node is in the tree. Layout, paint and input
/// are the child's.
pub struct Animate {
    child: Box<dyn Node>,
    clocks: Vec<Rc<dyn Clock>>,
    painted: Vec<Rc<core::cell::Cell<bool>>>,
}

impl Animate {
    /// `child`, with no animations yet.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            clocks: Vec::new(),
            painted: Vec::new(),
        }
    }

    /// Run `animated` too.
    pub fn with<T: Lerp>(mut self, animated: &Animated<T>) -> Self {
        self.clocks.push(animated.clock());
        self.painted.push(animated.painted());
        self
    }
}

impl Node for Animate {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        for p in &self.painted {
            p.set(true);
        }
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn is_collapsed(&self) -> bool {
        self.child.is_collapsed()
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut region = region.borrow_mut();
        for clock in &self.clocks {
            region.add_clock(clock);
        }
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

#[cfg(test)]
mod tests {
    use crate::animation::{easing, Animated};
    use crate::prelude::*;
    use crate::testing::Harness;

    #[test]
    fn a_target_set_before_the_first_frame_is_shown_at_once() {
        let on = Signal::new(false);
        let level = Animated::new(on.map(|o| if *o { 1.0 } else { 0.0 }), 300, easing::linear);
        on.set(true);
        assert_eq!(*level.signal().get(), 1.0);
        assert!(!level.animating());
        let mut h = Harness::new(Animate::new(Space::new(10.0, 10.0)).with(&level), (20, 20));
        h.frame();
        on.set(false);
        assert!(level.animating(), "after the first frame, changes animate");
    }

    #[test]
    fn an_animated_color_moves_to_each_new_target_over_its_duration() {
        let warm = Signal::new(false);
        let target = warm.map(|w| {
            if *w {
                Color::rgb(255, 0, 0)
            } else {
                Color::rgb(0, 0, 255)
            }
        });
        let fill = Animated::new(target, 100, easing::linear);
        let shown = fill.signal();
        let node = Animate::new(
            Decoration::new(Space::new(20.0, 20.0))
                .background(fill.signal().map(|c| Paint::from(*c))),
        )
        .with(&fill);
        let mut ui = Harness::new(node, (20, 20));
        let blue = ui.frame();
        warm.set(true);
        ui.advance(50);
        let half = *shown.get();
        assert!(
            half.r() > 100 && half.r() < 155 && half.b() > 100,
            "{half:?}"
        );
        assert!(ui.app().has_timers());
        let mid = ui.frame();
        assert!(mid != blue);
        ui.advance(50);
        assert_eq!(*shown.get(), Color::rgb(255, 0, 0));
        assert!(!ui.app().has_timers(), "done: the app can sleep");
        ui.advance(16);
        assert!(!fill.animating());
    }
}
