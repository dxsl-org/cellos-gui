// SPDX-License-Identifier: MIT OR Apache-2.0
//! TabWidget — pages under a row of tab titles; one page shows at a time.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use super::tab_bar::{Selection, TabBar};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Pages under a row of titles. Clicking a title, or Left/Right/Home/End on
/// the focused title row, or Ctrl+Tab / Ctrl+Shift+Tab from anywhere inside,
/// shows another page. Every page is built once and kept, so what is typed on
/// a page survives switching away and back; only the current page is laid
/// out, painted and gets input.
///
/// ```
/// use lipos::prelude::*;
///
/// let tab = Signal::new(0);
/// let tabs = TabWidget::new(&tab)
///     .tab("General", Text::new("General settings"))
///     .tab("About", Text::new("Version 1"));
/// # let _ = tabs;
/// ```
pub struct TabWidget {
    bar: TabBar,
    pages: Vec<Box<dyn Node>>,
    selection: Rc<RefCell<Selection>>,
    /// The title row's focus, which Ctrl+Tab takes along when it hides the
    /// page the focus was on.
    focus: crate::FocusHandle,
    bounds: Cell<Rect>,
}

impl TabWidget {
    /// No tabs yet; `current` is the index of the page shown (a signal the
    /// widget writes when the user switches, or a constant start page).
    pub fn new(current: impl Into<Value<i32>>) -> Self {
        let selection = Rc::new(RefCell::new(Selection {
            current: current.into(),
            on_changed: None,
            count: 0,
        }));
        let focus = crate::FocusHandle::default();
        let mut bar = TabBar::new(Rc::clone(&selection));
        bar.focus = Some(focus.clone());
        Self {
            bar,
            focus,
            pages: Vec::new(),
            selection,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Add a page titled `title`.
    pub fn tab(mut self, title: impl Into<Value<String>>, page: impl IntoNode) -> Self {
        self.bar.titles.push(title.into());
        self.pages.push(page.into_node());
        self.selection.borrow_mut().count = self.pages.len();
        self
    }

    /// Called with the new index after the user switches pages.
    pub fn on_changed(self, f: impl Fn(i32) + 'static) -> Self {
        self.selection.borrow_mut().on_changed = Some(Rc::new(f));
        self
    }

    /// Let `handle.focus()` give the title row the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = handle.clone();
        self.bar.focus = Some(handle.clone());
        self
    }

    fn current(&self) -> usize {
        self.selection.borrow().index()
    }

    /// The title row's and the page's constraints.
    fn split(&mut self, c: Constraints, cx: &mut crate::layout::LayoutCx<'_>, place: bool) -> Size {
        // The title row takes its own height; the page gets the rest.
        let bar_c = Constraints {
            origin: c.origin,
            min: Size::new(c.min.w, 0.0),
            max: Size::new(c.max.w, f32::INFINITY),
        };
        let bar = if place {
            self.bar.layout(bar_c, cx)
        } else {
            self.bar.measure(bar_c, cx)
        };
        let page_c = Constraints {
            origin: Point::new(c.origin.x, c.origin.y + bar.h),
            min: Size::new(c.min.w, (c.min.h - bar.h).max(0.0)),
            max: Size::new(c.max.w, (c.max.h - bar.h).max(0.0)),
        };
        let i = self.current();
        let page = match self.pages.get_mut(i) {
            Some(p) if place => p.layout(page_c, cx),
            Some(p) => p.measure(page_c, cx),
            None => Size::ZERO,
        };
        c.constrain(Size::new(bar.w.max(page.w), bar.h + page.h))
    }
}

impl Node for TabWidget {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.split(constraints, cx, true);
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.split(constraints, cx, false)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.bar.paint(cx);
        if let Some(page) = self.pages.get(self.current()) {
            page.paint(cx);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if self.bar.event(event, cx) {
            return true;
        }
        let i = self.current();
        self.pages.get_mut(i).is_some_and(|p| p.event(event, cx))
    }

    fn unhandled_key(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        match event {
            Event::KeyPress {
                key: KeyCode::Tab,
                modifiers,
            } if modifiers.ctrl => {
                let step = if modifiers.shift { -1 } else { 1 };
                if self.selection.borrow().step(step) {
                    self.focus.focus();
                }
                true
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        // Another page has another size and other children: lay out again.
        let handle = self
            .selection
            .borrow()
            .current
            .subscribe(move || region.borrow_mut().request_layout());
        alloc::vec![handle]
    }

    /// Slot 0 is the title row; slot `1 + i` is page `i`, filled only while it
    /// shows, so focus paths into a page stay valid.
    fn child_count(&self) -> usize {
        1 + self.pages.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        match index {
            0 => Some(&self.bar),
            i if i - 1 == self.current() => self.pages.get(i - 1).map(|p| &**p),
            _ => None,
        }
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        let current = self.current();
        match index {
            0 => Some(&mut self.bar),
            i if i - 1 == current => self.pages.get_mut(i - 1).map(|p| &mut **p),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "tab_widget_tests.rs"]
mod tests;
