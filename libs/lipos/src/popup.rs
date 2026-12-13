// SPDX-License-Identifier: MIT OR Apache-2.0
//! Popups next to a widget: where they go ([`Placement`], [`place`]) and how
//! code opens and closes them ([`PopupHandle`], shown by a
//! [`PopupAnchor`](crate::widgets::PopupAnchor)).

extern crate alloc;
use alloc::boxed::Box;
use alloc::rc::Rc;
use core::cell::Cell;

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;

/// Where a popup goes relative to its anchor rectangle. A side that has no
/// room flips to the opposite one; the popup is then kept inside the window.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Placement {
    /// Under the anchor, left edges aligned (drop-down lists, menus).
    Below,
    /// Over the anchor, left edges aligned.
    Above,
    /// Right of the anchor, top edges aligned (submenus).
    Right,
    /// Left of the anchor, top edges aligned.
    Left,
    /// Top-left corner at this window point (context menus); opens leftwards
    /// or upwards when there is no room.
    At(Point),
}

/// The top-left corner of a popup of `size` placed by `placement` next to
/// `anchor` in a window of `window` size.
pub fn place(anchor: Rect, size: Size, window: Size, placement: Placement) -> Point {
    // `start` when the popup fits there, else `flipped` when that fits, else
    // `start` pulled back inside the window.
    let pick = |start: f32, flipped: f32, len: f32, room: f32| {
        if start + len <= room || flipped < 0.0 {
            start.min(room - len).max(0.0)
        } else {
            flipped
        }
    };
    let clamp = |v: f32, len: f32, room: f32| v.min(room - len).max(0.0);
    let (bottom, right) = (anchor.y + anchor.h, anchor.x + anchor.w);
    let (x, y) = match placement {
        Placement::Below => (
            clamp(anchor.x, size.w, window.w),
            pick(bottom, anchor.y - size.h, size.h, window.h),
        ),
        Placement::Above => (
            clamp(anchor.x, size.w, window.w),
            if anchor.y - size.h >= 0.0 {
                anchor.y - size.h
            } else {
                pick(bottom, anchor.y - size.h, size.h, window.h)
            },
        ),
        Placement::Right => (
            pick(right, anchor.x - size.w, size.w, window.w),
            clamp(anchor.y, size.h, window.h),
        ),
        Placement::Left => (
            if anchor.x - size.w >= 0.0 {
                anchor.x - size.w
            } else {
                pick(right, anchor.x - size.w, size.w, window.w)
            },
            clamp(anchor.y, size.h, window.h),
        ),
        Placement::At(p) => (
            pick(p.x, p.x - size.w, size.w, window.w),
            pick(p.y, p.y - size.h, size.h, window.h),
        ),
    };
    Point::new(x, y)
}

/// A widget laid out at its own size where `placement` puts it next to
/// `anchor`: the body of a popup.
pub(crate) struct Placed {
    child: Box<dyn Node>,
    anchor: Anchor,
    placement: Placement,
}

/// What a popup is placed next to.
enum Anchor {
    Fixed(Rect),
    /// A widget's bounds, kept up to date by it: the popup is placed again
    /// (and flips again) at each layout. `Placement::At` is then relative
    /// to the anchor's top-left corner.
    Following(Rc<Cell<Rect>>),
}

impl Placed {
    pub(crate) fn new(child: impl IntoNode, anchor: Rect, placement: Placement) -> Self {
        Self {
            child: child.into_node(),
            anchor: Anchor::Fixed(anchor),
            placement,
        }
    }

    /// Placed next to `anchor` wherever it is at each layout.
    pub(crate) fn following(
        child: impl IntoNode,
        anchor: Rc<Cell<Rect>>,
        placement: Placement,
    ) -> Self {
        Self {
            child: child.into_node(),
            anchor: Anchor::Following(anchor),
            placement,
        }
    }

    /// The anchor rectangle and placement now.
    fn target(&self) -> (Rect, Placement) {
        match &self.anchor {
            Anchor::Fixed(r) => (*r, self.placement),
            Anchor::Following(cell) => {
                let r = cell.get();
                let placement = match self.placement {
                    Placement::At(p) => Placement::At(Point::new(r.x + p.x, r.y + p.y)),
                    other => other,
                };
                (r, placement)
            }
        }
    }
}

impl Node for Placed {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let window = constraints.max;
        let size = self
            .child
            .measure(Constraints::new(Point::ZERO, window), cx);
        let size = Size::new(size.w.min(window.w), size.h.min(window.h));
        let (anchor, placement) = self.target();
        let at = place(anchor, size, window, placement);
        self.child.layout(Constraints::new(at, size), cx)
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

/// What code asked a popup to do.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum Request {
    /// Open next to the anchor, or at this point inside it.
    Show(Option<Point>),
    Close,
}

struct State {
    requests: Signal<u32>,
    pending: Cell<Option<Request>>,
    /// Overlay entries showing it: a reopen pushes the new entry before the
    /// old one is removed.
    open: Cell<u32>,
}

/// Opens and closes one popup from code: give a clone to a
/// [`PopupAnchor`](crate::widgets::PopupAnchor) with the popup's content,
/// then call [`show`](Self::show). The popup opens at the next tick, closes on
/// [`close`](Self::close), Escape or a press outside it.
///
/// ```
/// use lipos::prelude::*;
///
/// let menu = PopupHandle::new();
/// let button = Button::new("More").on_clicked({
///     let menu = menu.clone();
///     move || menu.show()
/// });
/// let more = PopupAnchor::new(button).popup(&menu, || Card::new(Text::new("Settings")));
/// # let _ = more;
/// ```
#[derive(Clone)]
pub struct PopupHandle {
    state: Rc<State>,
}

impl Default for PopupHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl PopupHandle {
    /// A closed popup no anchor holds yet.
    pub fn new() -> Self {
        Self {
            state: Rc::new(State {
                requests: Signal::new(0),
                pending: Cell::new(None),
                open: Cell::new(0),
            }),
        }
    }

    /// Open the popup below its anchor (above when there is no room).
    pub fn show(&self) {
        self.ask(Request::Show(None));
    }

    /// Open the popup with its top-left corner at `(x, y)` from the anchor's
    /// top-left corner, as a context menu opens at the pointer.
    pub fn show_at(&self, x: f32, y: f32) {
        self.ask(Request::Show(Some(Point::new(x, y))));
    }

    /// Close the popup if it is open.
    pub fn close(&self) {
        self.ask(Request::Close);
    }

    /// Whether the popup is on screen.
    pub fn is_open(&self) -> bool {
        self.state.open.get() > 0
    }

    fn ask(&self, request: Request) {
        self.state.pending.set(Some(request));
        self.state.requests.update(|n| *n = n.wrapping_add(1));
    }

    pub(crate) fn take(&self) -> Option<Request> {
        self.state.pending.take()
    }

    pub(crate) fn requests(&self) -> &Signal<u32> {
        &self.state.requests
    }

    /// Identifies this handle's popup on the overlay stack.
    pub(crate) fn id(&self) -> usize {
        Rc::as_ptr(&self.state) as *const () as usize
    }

    /// Marks the popup open until the returned owner is dropped with its
    /// overlay entry.
    pub(crate) fn owner(&self) -> Owner {
        self.state.open.set(self.state.open.get() + 1);
        Owner {
            state: self.state.clone(),
        }
    }
}

/// Held by an open popup's overlay entry: dropping it marks the popup closed.
pub(crate) struct Owner {
    state: Rc<State>,
}

impl Owner {
    pub(crate) fn id(&self) -> usize {
        Rc::as_ptr(&self.state) as *const () as usize
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.state.open.set(self.state.open.get().saturating_sub(1));
    }
}

#[cfg(test)]
#[path = "popup_tests.rs"]
mod tests;
