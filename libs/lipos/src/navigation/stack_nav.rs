// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`StackNavigator`]: one page at a time, with a history and a slide.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use super::navigator::{Navigator, Shared, Slide};
use super::router::Router;
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

/// Which way pages slide: forward (push) brings the new page in from the
/// right, backward (pop) from the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlideDir {
    /// A push: the new page comes in from the right.
    Forward,
    /// A pop: the previous page comes back from the left.
    Backward,
}

/// Shows one page of a [`Router`] at a time, anywhere in a tree: the whole
/// window or a part of a page.
///
/// Move between pages with its [`Navigator`] ([`navigator`](Self::navigator)),
/// cloned into the pages' buttons. While a page slides in, the old one
/// slides out (drawn moved, through `Canvas::paint_layer`; layout is
/// untouched) and input waits until the slide ends. The slide runs on the
/// app's frames by itself.
pub struct StackNavigator<K: Clone + PartialEq + 'static> {
    shared: Rc<Shared<K>>,
    current: Box<dyn Node>,
    prev: Option<Box<dyn Node>>,
    dir: SlideDir,
    slide: Rc<Slide>,
    bounds: Cell<Rect>,
}

impl<K: Clone + PartialEq + 'static> StackNavigator<K> {
    /// Show `router`'s current page (its initial key's; nothing if that key
    /// has no page).
    pub fn new(router: Router<K>) -> Self {
        let key = router.current_key().clone();
        let shared = Rc::new(Shared {
            router: RefCell::new(router),
            pending: RefCell::new(Vec::new()),
            current: Signal::new(key),
            generation: Cell::new(0),
            shown: Cell::new(true),
        });
        let current = Navigator(Rc::clone(&shared))
            .build_current()
            .unwrap_or_else(|| Box::new(crate::widgets::Space::new(0.0, 0.0)));
        Self {
            shared,
            current,
            prev: None,
            dir: SlideDir::Forward,
            slide: Rc::new(Slide {
                elapsed: Cell::new(0),
                running: Cell::new(false),
                frame: Signal::new(0),
            }),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// The handle that moves this navigator between its pages.
    pub fn navigator(&self) -> Navigator<K> {
        Navigator(Rc::clone(&self.shared))
    }

    /// Put the last page a navigation built on screen; the page shown until
    /// now slides out (or goes at once, without a slide or under reduced
    /// motion).
    fn take_pending(&mut self) {
        // Taken out first: the skipped pages drop with the borrow released.
        let pending = core::mem::take(&mut *self.shared.pending.borrow_mut());
        let Some((page, slide)) = pending.into_iter().next_back() else {
            return;
        };
        let old = core::mem::replace(&mut self.current, page);
        match slide.filter(|_| !crate::theme::reduced_motion()) {
            Some(dir) => {
                self.prev = Some(old);
                self.dir = dir;
                self.slide.start();
            }
            None => {
                self.prev = None;
                self.slide.running.set(false);
            }
        }
    }

    fn sliding(&self) -> Option<&dyn Node> {
        self.prev.as_deref().filter(|_| self.slide.running.get())
    }
}

impl<K: Clone + PartialEq + 'static> Drop for StackNavigator<K> {
    /// Pages built but never shown hold navigators, which hold them: let
    /// them go with the navigator, and later ones go at once.
    fn drop(&mut self) {
        self.shared.shown.set(false);
        let pending = core::mem::take(&mut *self.shared.pending.borrow_mut());
        drop(pending);
    }
}

impl<K: Clone + PartialEq + 'static> Node for StackNavigator<K> {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.take_pending();
        if !self.slide.running.get() {
            self.prev = None;
        }
        let size = self.current.layout(constraints, cx);
        if let Some(prev) = &mut self.prev {
            prev.layout(constraints, cx);
        }
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    /// A parent measures before it lays out: the page a navigation built is
    /// the one measured.
    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.take_pending();
        self.current.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        let b = self.bounds.get();
        self.bounds.set(b.offset(d.x, d.y));
        let moved = self.current.translate(d);
        self.prev
            .as_mut()
            .map_or(moved, |p| p.translate(d) && moved)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let Some(prev) = self.sliding() else {
            return self.current.paint(cx);
        };
        let bounds = self.bounds.get();
        // Ease out: fast at first, settling into place.
        let t = 1.0 - (1.0 - self.slide.t()) * (1.0 - self.slide.t());
        let sign = if self.dir == SlideDir::Forward {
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
                frame,
            } = &mut *cx;
            canvas.paint_layer(page.bounds(), &style, &mut |canvas| {
                page.paint(&mut RenderCtx {
                    canvas,
                    font,
                    theme: *theme,
                    frame: *frame,
                });
            });
        }
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        // Input waits for the slide: a press must not land on either page
        // while both move.
        if self.sliding().is_some() {
            return true;
        }
        self.current.event(event, cx)
    }

    /// A navigation lays the navigator out again; the slide repaints it on
    /// every frame while it runs, and its end lays out again to let the old
    /// page go.
    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.slide.clone();
        region.borrow_mut().add_clock(&clock);
        let bounds = self.bounds.get();
        let repaint = region.clone();
        // Weak: the subscription lives in the slide's own signal.
        let slide = Rc::downgrade(&self.slide);
        alloc::vec![
            self.shared
                .current
                .subscribe(move || region.borrow_mut().request_layout()),
            self.slide.frame.subscribe(move || {
                let mut region = repaint.borrow_mut();
                region.mark(bounds);
                if slide.upgrade().is_some_and(|s| !s.running.get()) {
                    region.request_layout();
                }
            }),
        ]
    }

    /// Only the current page is a child: the page sliding out is laid out
    /// and drawn here, but focus, access keys, shortcuts, subscriptions and
    /// assistive technologies never reach it (it is leaving; the slide
    /// repaints it every frame).
    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.current)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.current)
    }
}

#[cfg(test)]
#[path = "stack_nav_tests.rs"]
mod tests;
