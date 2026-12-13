// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tooltip — a short hint that appears when the mouse rests on a widget.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::PopupHandle;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;
use crate::widgets::{Card, PopupAnchor, Text};

/// The hint's offset below the pointer.
const BELOW: f32 = 20.0;

struct Rest {
    /// Milliseconds to rest before the hint shows: set, or the theme's.
    delay: Cell<u32>,
    over: Cell<bool>,
    waited: Cell<u32>,
    at: Cell<Point>,
    popup: PopupHandle,
}

impl Rest {
    fn leave(&self) {
        self.over.set(false);
        self.waited.set(0);
        if self.popup.is_open() {
            self.popup.close();
        }
    }
}

impl Clock for Rest {
    fn advance(&self, dt_ms: u32) {
        if !self.over.get() || self.popup.is_open() {
            return;
        }
        let waited = self.waited.get().saturating_add(dt_ms);
        self.waited.set(waited);
        if waited >= self.delay.get() {
            let at = self.at.get();
            self.popup.show_at(at.x, at.y + BELOW);
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        (self.over.get() && !self.popup.is_open())
            .then(|| self.delay.get().saturating_sub(self.waited.get()))
    }
}

/// Wraps `child` and shows `text` under the pointer once the mouse rests
/// on the child for [`delay_ms`](Self::delay_ms) (the theme's
/// [`tooltip_delay_ms`](crate::Theme::tooltip_delay_ms), half a second by
/// default); moving off it or pressing hides it.
/// Touch input never shows it. In `.lipos` it is the `tooltip` property of
/// every element ([`Decoration::tooltip`](super::Decoration::tooltip)).
pub struct Tooltip {
    inner: Box<dyn Node>,
    rest: Rc<Rest>,
    /// The delay set with `delay_ms`; `None`: the theme's.
    delay: Option<u32>,
    _text: Value<String>,
}

impl Tooltip {
    /// `child` with the hint `text`.
    pub fn new(child: impl IntoNode, text: impl Into<Value<String>>) -> Self {
        let text: Value<String> = text.into();
        let shown = Signal::clone(&text);
        let popup = PopupHandle::new();
        let inner = PopupAnchor::new(child).popup(&popup, move || {
            Card::new(Text::new(shown.clone())).padding(4.0)
        });
        Self {
            inner: inner.into_node(),
            rest: Rc::new(Rest {
                delay: Cell::new(500),
                over: Cell::new(false),
                waited: Cell::new(0),
                at: Cell::new(Point::ZERO),
                popup,
            }),
            delay: None,
            _text: text,
        }
    }

    /// Show the hint after the pointer rests `ms` milliseconds, instead of
    /// the theme's delay.
    pub fn delay_ms(mut self, ms: u32) -> Self {
        self.delay = Some(ms);
        self.rest.delay.set(ms);
        self
    }
}

impl Node for Tooltip {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.rest
            .delay
            .set(self.delay.unwrap_or_else(|| cx.theme.tooltip_delay_ms()));
        self.inner.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.inner.bounds();
        match event {
            Event::MouseMove { pos } if b.contains(*pos) => {
                if !self.rest.over.get() {
                    self.rest.over.set(true);
                    self.rest.waited.set(0);
                }
                if !self.rest.popup.is_open() {
                    self.rest.at.set(Point::new(pos.x - b.x, pos.y - b.y));
                }
            }
            Event::MouseMove { .. } => self.rest.leave(),
            Event::MousePress { .. } | Event::TouchBegin { .. } | Event::Scroll { .. } => {
                self.rest.leave()
            }
            _ => {}
        }
        self.inner.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.rest.clone();
        region.borrow_mut().add_clock(&clock);
        Vec::new()
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.inner)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.inner)
    }
}
