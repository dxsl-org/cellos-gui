// SPDX-License-Identifier: MIT OR Apache-2.0
//! SpinBox — a whole number typed in a field or stepped with − / + buttons,
//! the arrow keys and the wheel.

extern crate alloc;
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Constraints, Length, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;
use crate::widgets::{Button, Decoration, FlexBox, FlexItem, TextEdit};

type OnChange = RefCell<Option<Box<dyn Fn(i32)>>>;

/// What the field, the buttons and the keys share.
struct Shared {
    value: Signal<i32>,
    text: Signal<String>,
    minimum: Cell<i32>,
    maximum: Cell<i32>,
    step: Cell<i32>,
    on_change: OnChange,
}

impl Shared {
    fn clamp(&self, v: i64) -> i32 {
        v.clamp(self.minimum.get().into(), self.maximum.get().into()) as i32
    }

    /// Make `v` (clamped) the value; the field shows it.
    fn choose(&self, v: i64) {
        let v = self.clamp(v);
        if v != *self.value.get() {
            self.value.set(v);
            if let Some(cb) = &*self.on_change.borrow() {
                cb(v);
            }
        }
        self.show();
    }

    fn by(&self, steps: i64) {
        let v = i64::from(*self.value.get()) + steps * i64::from(self.step.get());
        self.choose(v);
    }

    /// The field shows the value, unless it already reads as it.
    fn show(&self) {
        let v = *self.value.get();
        if self.text.get().trim().parse::<i32>().ok() != Some(v) {
            self.text.set(format!("{v}"));
        }
    }

    fn typed(&self, text: &str) -> Option<i64> {
        text.trim().parse::<i64>().ok()
    }
}

/// A whole number in `[minimum, maximum]` (default `[0, 100]`), bound to
/// `value`: typed (taken when it parses inside the range, clamped on Enter,
/// put back when it does not parse), stepped by `step` (default 1) with the
/// − / + buttons, Up / Down (Page Up / Page Down: ten steps) and the wheel.
/// One stop in the Tab order: the field.
pub struct SpinBox {
    value: Value<i32>,
    shared: Rc<Shared>,
    inner: Box<dyn Node>,
    /// `None`: the field at [`FIELD_MIN`] beside the buttons, at their size.
    width: Option<Length>,
}

/// The narrowest the field gets: room for a few digits inside the widest
/// field padding a design uses.
const FIELD_MIN: f32 = 72.0;

impl SpinBox {
    /// A spin box bound to `value`.
    pub fn new(value: impl Into<Value<i32>>) -> Self {
        let value: Value<i32> = value.into();
        let shared = Rc::new(Shared {
            value: Signal::clone(&value),
            text: Signal::new(format!("{}", *value.get())),
            minimum: Cell::new(0),
            maximum: Cell::new(100),
            step: Cell::new(1),
            on_change: RefCell::new(None),
        });
        let (edited, submitted) = (shared.clone(), shared.clone());
        let field = TextEdit::new(shared.text.clone())
            .width(Length::Fixed(FIELD_MIN))
            .on_edited(move |t| {
                // Taken while typing only when it already fits.
                if let Some(v) = edited.typed(t) {
                    if edited.clamp(v) as i64 == v && v as i32 != *edited.value.get() {
                        edited.choose(v);
                    }
                }
            })
            .on_submitted(move |t| match submitted.typed(t) {
                Some(v) => submitted.choose(v),
                None => submitted.choose((*submitted.value.get()).into()),
            });
        let button = |label: &str, steps: i64| {
            let s = shared.clone();
            Decoration::new(Button::new(label).on_clicked(move || s.by(steps))).focusable(false)
        };
        let inner = FlexBox::row()
            .gap(2.0)
            .item(FlexItem::grow(field, 1.0).min_size(FIELD_MIN))
            .child(button("\u{2212}", -1))
            .child(button("+", 1));
        Self {
            value,
            shared,
            inner: inner.into_node(),
            width: None,
        }
    }

    /// The smallest value (default 0).
    pub fn minimum(self, minimum: i32) -> Self {
        self.shared.minimum.set(minimum);
        self
    }

    /// The largest value (default 100).
    pub fn maximum(self, maximum: i32) -> Self {
        self.shared.maximum.set(maximum);
        self
    }

    /// How much a button, an arrow key or a wheel notch changes the value (default 1).
    pub fn step(self, step: i32) -> Self {
        self.shared.step.set(step.max(1));
        self
    }

    /// Width; the field takes what the buttons leave, at least 72 px (a
    /// narrower width squeezes the buttons). Default: the narrowest that
    /// leaves the field its 72 px.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Callback fired with every value the user picks.
    pub fn on_changed(self, f: impl Fn(i32) + 'static) -> Self {
        *self.shared.on_change.borrow_mut() = Some(Box::new(f));
        self
    }
}

impl Node for SpinBox {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let mut c = constraints;
        let mut natural = || {
            let mut loose = constraints;
            (loose.min.w, loose.max.w) = (0.0, f32::INFINITY);
            self.inner.measure(loose, cx).w
        };
        let w = match self.width {
            Some(width) => width.resolve(constraints.max.w, natural()),
            None => natural(),
        };
        c.max.w = w.min(constraints.max.w);
        c.min.w = c.min.w.min(c.max.w);
        self.inner.layout(c, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if let Event::Scroll { pos, delta_y, .. } = event {
            if self.inner.bounds().contains(*pos) && *delta_y != 0.0 {
                self.shared.by(if *delta_y > 0.0 { 1 } else { -1 });
                return true;
            }
        }
        self.inner.event(event, cx)
    }

    fn unhandled_key(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Event::KeyPress { key, .. } = event else {
            return false;
        };
        let steps = match key {
            KeyCode::Up => 1,
            KeyCode::Down => -1,
            KeyCode::PageUp => 10,
            KeyCode::PageDown => -10,
            _ => return false,
        };
        self.shared.by(steps);
        true
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        // A value set from outside shows in the field.
        let shared = self.shared.clone();
        alloc::vec![self.value.subscribe(move || shared.show())]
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

#[cfg(test)]
#[path = "spin_box_tests.rs"]
mod tests;
