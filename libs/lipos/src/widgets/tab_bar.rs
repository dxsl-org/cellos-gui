// SPDX-License-Identifier: MIT OR Apache-2.0
//! The row of tab titles at the top of a [`TabWidget`](super::TabWidget): its
//! own node, so the focus ring and keyboard focus sit on the bar, not on the
//! page.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Space left and right of a title.
const PAD_X: f32 = 12.0;
/// Space above and below a title.
const PAD_Y: f32 = 8.0;
/// Height of the current tab's underline.
const UNDERLINE: f32 = 2.0;

/// What the bar and its widget share: the current tab and who to tell.
pub(super) struct Selection {
    pub current: Value<i32>,
    pub on_changed: Option<Rc<dyn Fn(i32)>>,
    pub count: usize,
}

impl Selection {
    /// The current tab, clamped to the tabs there are.
    pub fn index(&self) -> usize {
        (*self.current.get()).clamp(0, self.count.saturating_sub(1) as i32) as usize
    }

    /// Make tab `i` current; `true` if it changed.
    pub fn select(&self, i: usize) -> bool {
        if i >= self.count || i == self.index() {
            return false;
        }
        self.current.set(i as i32);
        if let Some(f) = &self.on_changed {
            f(i as i32);
        }
        true
    }

    /// The tab `step` away from the current one, wrapping.
    pub fn step(&self, step: i32) -> bool {
        let n = self.count as i32;
        n > 0 && self.select((self.index() as i32 + step).rem_euclid(n) as usize)
    }
}

pub(super) struct TabBar {
    pub titles: Vec<Value<String>>,
    pub selection: Rc<RefCell<Selection>>,
    pub focus: Option<crate::FocusHandle>,
    /// Left edge and width of each title, from the last layout.
    spans: RefCell<Vec<(f32, f32)>>,
    bounds: Cell<Rect>,
}

impl TabBar {
    pub fn new(selection: Rc<RefCell<Selection>>) -> Self {
        Self {
            titles: Vec::new(),
            selection,
            focus: None,
            spans: RefCell::new(Vec::new()),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    fn tab_at(&self, pos: Point) -> Option<usize> {
        let b = self.bounds.get();
        if !b.contains(pos) {
            return None;
        }
        self.spans
            .borrow()
            .iter()
            .position(|&(x, w)| pos.x >= x && pos.x < x + w)
    }
}

impl Node for TabBar {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let mut spans = self.spans.borrow_mut();
        spans.clear();
        let mut x = constraints.origin.x;
        for title in &self.titles {
            let w = cx.font.measure(&title.get()) + 2.0 * PAD_X;
            spans.push((x, w));
            x += w;
        }
        let natural = Size::new(
            x - constraints.origin.x,
            cx.font.line_height() + 2.0 * PAD_Y,
        );
        let size = constraints.constrain(Size::new(constraints.fill_w(natural.w), natural.h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let current = self.selection.borrow().index();
        let line_h = cx.line_height();
        for (i, (title, &(x, w))) in self
            .titles
            .iter()
            .zip(self.spans.borrow().iter())
            .enumerate()
        {
            let selected = i == current;
            let color = if selected {
                cx.theme.text_primary()
            } else {
                cx.theme.text_secondary()
            };
            let y = b.y + (b.h - line_h) * 0.5;
            cx.draw_text(Point::new(x + PAD_X, y), &title.get(), color);
            if selected {
                let underline = Rect::new(x, b.y + b.h - UNDERLINE, w, UNDERLINE);
                cx.canvas
                    .fill_round_rect(underline, Radii::ZERO, &Paint::from(cx.theme.accent()));
            }
        }
        let rule = Rect::new(b.x, b.y + b.h - 1.0, b.w, 1.0);
        cx.canvas.fill_rect(rule, cx.theme.divider());
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let selection = self.selection.borrow();
        let changed = match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => match self.tab_at(*pos) {
                Some(i) => {
                    selection.select(i);
                    return true;
                }
                None => return false,
            },
            Event::KeyPress { key, modifiers } if !modifiers.ctrl => match key {
                KeyCode::Left => selection.step(-1),
                KeyCode::Right => selection.step(1),
                KeyCode::Home => selection.select(0),
                KeyCode::End => selection.select(selection.count.saturating_sub(1)),
                _ => return false,
            },
            _ => return false,
        };
        if changed {
            cx.repaint(self.bounds.get());
        }
        true
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        for title in &self.titles {
            let region = region.clone();
            // A new title may need another width.
            handles.push(title.subscribe(move || region.borrow_mut().request_layout()));
        }
        handles
    }
}
