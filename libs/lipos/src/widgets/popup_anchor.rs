// SPDX-License-Identifier: MIT OR Apache-2.0
//! `PopupAnchor` — a widget that popups open next to. In `.lipos` it is what a
//! `PopupWindow` inside an element becomes.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::overlay::{OverlayAction, OverlayEntry};
use crate::popup::{Placed, Placement, PopupHandle, Request};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

type Build = Rc<dyn Fn() -> Box<dyn Node>>;

/// Wraps `child`, unchanged, and opens popups next to it when their
/// [`PopupHandle`]s ask. Each [`show`](PopupHandle::show) builds the popup's
/// content anew, so it reads the signals it is built on at that moment. An
/// open popup follows the child when it moves (scrolled, laid out again),
/// flipping to the other side when it no longer fits.
pub struct PopupAnchor {
    child: Box<dyn Node>,
    popups: Vec<(PopupHandle, Build)>,
    /// The child's bounds, shared with the open popups.
    anchor: Rc<Cell<Rect>>,
    /// Where to ask for a layout when the child moves under an open popup.
    region: RefCell<Option<DirtyRegion>>,
}

impl PopupAnchor {
    /// `child` with no popups yet.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            popups: Vec::new(),
            anchor: Rc::new(Cell::new(Rect::ZERO)),
            region: RefCell::new(None),
        }
    }

    /// Keep the anchor at the child's bounds; an open popup is placed again.
    fn follow(&self) {
        let now = self.child.bounds();
        if self.anchor.replace(now) != now && self.popups.iter().any(|(h, _)| h.is_open()) {
            if let Some(region) = &*self.region.borrow() {
                region.borrow_mut().request_layout();
            }
        }
    }

    /// A popup `handle` opens, built by `content`.
    pub fn popup<N: IntoNode>(
        mut self,
        handle: &PopupHandle,
        content: impl Fn() -> N + 'static,
    ) -> Self {
        self.popups
            .push((handle.clone(), Rc::new(move || content().into_node())));
        self
    }
}

/// Apply what `handle` asked, next to `anchor`.
fn serve(handle: &PopupHandle, build: &Build, anchor: &Rc<Cell<Rect>>, region: &DirtyRegion) {
    let Some(request) = handle.take() else { return };
    let mut region = region.borrow_mut();
    if handle.is_open() {
        region.push_overlay(OverlayAction::Close(handle.id()));
    }
    if let Request::Show(at) = request {
        let placement = match at {
            None => Placement::Below,
            Some(p) => Placement::At(Point::new(p.x, p.y)),
        };
        let placed = Placed::following(build(), Rc::clone(anchor), placement);
        let mut entry = OverlayEntry::popup(Box::new(placed));
        entry.owner = Some(handle.owner());
        region.push_overlay(OverlayAction::Push(entry));
    }
}

impl Node for PopupAnchor {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let size = self.child.layout(constraints, cx);
        self.follow();
        size
    }

    fn translate(&mut self, d: Point) -> bool {
        let moved = self.child.translate(d);
        self.follow();
        moved
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.anchor.set(self.child.bounds());
        *self.region.borrow_mut() = Some(region.clone());
        let mut handles = Vec::new();
        for (handle, build) in &self.popups {
            // A request made before this subscription (before the first layout)
            // is served now.
            serve(handle, build, &self.anchor, &region);
            let (h, b, r, a) = (
                handle.clone(),
                build.clone(),
                region.clone(),
                Rc::clone(&self.anchor),
            );
            handles.push(handle.requests().subscribe(move || serve(&h, &b, &a, &r)));
        }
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
