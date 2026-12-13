// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::boxed::Box;
use core::cell::Cell;

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;

use super::router::Router;

/// Which way pages slide: forward (push) brings the new page in from the
/// right, backward (pop) from the left.
#[derive(Clone, Copy, PartialEq)]
pub enum SlideDir {
    Forward,
    Backward,
}

/// Stack navigator — displays one page at a time.
///
/// Call `push()` / `pop()` to navigate; the navigator swaps the active page.
/// While [`tick_animation`](Self::tick_animation) advances a transition,
/// the old page slides out and the new one in (drawn moved, through
/// `Canvas::paint_layer`; layout is untouched).
///
/// Wrap `StackNavigator` as the root widget of your `App`. Call `push()` and
/// `pop()` directly on the navigator (the inner `Router` is also pub for key
/// inspection via `router.current_key()`).
pub struct StackNavigator<K: Clone + PartialEq + 'static> {
    pub router: Router<K>,
    current: Box<dyn Node>,
    prev: Option<Box<dyn Node>>,
    /// Animation progress: 0.0 = transition start, 1.0 = complete.
    slide_t: f32,
    slide_dir: SlideDir,
    animating: bool,
    bounds: Cell<Rect>,
}

impl<K: Clone + PartialEq + 'static> StackNavigator<K> {
    /// Create a navigator with `initial_widget` displayed first.
    pub fn new(router: Router<K>, initial_widget: Box<dyn Node>) -> Self {
        Self {
            router,
            current: initial_widget,
            prev: None,
            slide_t: 1.0,
            slide_dir: SlideDir::Forward,
            animating: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Navigate forward (push). Returns `false` if the key is not registered.
    pub fn push(&mut self, key: K) -> bool {
        if let Some(new_widget) = self.router.push(key) {
            let old = core::mem::replace(&mut self.current, new_widget);
            self.prev = Some(old);
            self.slide_t = 0.0;
            self.slide_dir = SlideDir::Forward;
            self.animating = true;
            true
        } else {
            false
        }
    }

    /// Navigate back (pop). Returns `false` if already at root.
    pub fn pop(&mut self) -> bool {
        if let Some((_, new_widget)) = self.router.pop() {
            let old = core::mem::replace(&mut self.current, new_widget);
            self.prev = Some(old);
            self.slide_t = 0.0;
            self.slide_dir = SlideDir::Backward;
            self.animating = true;
            true
        } else {
            false
        }
    }

    pub fn can_pop(&self) -> bool {
        self.router.can_pop()
    }

    /// Advance slide animation by `dt_ms` milliseconds (200 ms total transition).
    ///
    /// Returns `true` while animating; returns `false` once complete and the
    /// previous page has been dropped. Call from the app's animation loop.
    pub fn tick_animation(&mut self, dt_ms: u32) -> bool {
        if !self.animating {
            return false;
        }
        self.slide_t += dt_ms as f32 / 200.0;
        if self.slide_t >= 1.0 {
            self.slide_t = 1.0;
            self.animating = false;
            self.prev = None;
        }
        self.animating
    }
}

impl<K: Clone + PartialEq + 'static> Node for StackNavigator<K> {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.current.layout(constraints, cx);
        if let Some(prev) = &mut self.prev {
            prev.layout(constraints, cx);
        }
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.current.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let Some(prev) = self.prev.as_deref().filter(|_| self.animating) else {
            return self.current.paint(cx);
        };
        let bounds = self.bounds.get();
        // Ease out: fast at first, settling into place.
        let t = 1.0 - (1.0 - self.slide_t) * (1.0 - self.slide_t);
        let sign = if self.slide_dir == SlideDir::Forward {
            1.0
        } else {
            -1.0
        };
        let (out, into) = (-sign * t * bounds.w, sign * (1.0 - t) * bounds.w);
        cx.canvas.push_clip(bounds, crate::canvas::Radii::ZERO);
        for (page, dx) in [(prev, out), (&*self.current, into)] {
            let style = crate::canvas::LayerStyle {
                opacity: 1.0,
                transform: crate::math::Affine::translate(libm::roundf(dx), 0.0),
            };
            let RenderCtx {
                canvas,
                font,
                theme,
                cull_margin,
            } = &mut *cx;
            canvas.paint_layer(page.bounds(), &style, &mut |canvas| {
                page.paint(&mut RenderCtx {
                    canvas,
                    font,
                    theme: *theme,
                    cull_margin: *cull_margin,
                });
            });
        }
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        // Block input during transitions to avoid double-firing on both pages.
        if self.animating {
            return true;
        }
        self.current.event(event, cx)
    }

    /// Slot 0 is the current page; slot 1 the page sliding out.
    fn child_count(&self) -> usize {
        2
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        match index {
            0 => Some(&*self.current),
            1 => self.prev.as_deref(),
            _ => None,
        }
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        match index {
            0 => Some(&mut *self.current),
            1 => self.prev.as_deref_mut().map(|p| p as &mut dyn Node),
            _ => None,
        }
    }
}
