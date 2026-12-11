// SPDX-License-Identifier: MIT OR Apache-2.0
//! DatePicker — a button showing a date that opens a month calendar.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};
use core::cell::RefCell;

use crate::date::{Date, DateLabels};
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Constraints, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::PopupHandle;
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;
use crate::widgets::{Button, PopupAnchor};

#[path = "date_calendar.rs"]
mod calendar;

type OnAccepted = RefCell<Option<Box<dyn Fn(Date)>>>;

/// What the button, the calendar and the keys share.
struct Picker {
    value: Signal<Date>,
    /// The day the keys move in the open calendar.
    cursor: Signal<Date>,
    today: RefCell<Option<Date>>,
    labels: Signal<DateLabels>,
    range: RefCell<(Date, Date)>,
    popup: PopupHandle,
    on_accepted: OnAccepted,
}

impl Picker {
    fn allowed(&self, d: Date) -> bool {
        let (lo, hi) = *self.range.borrow();
        d.is_valid() && d >= lo && d <= hi
    }

    fn open(&self) {
        let v = *self.value.get();
        let start = if v.is_valid() {
            v
        } else {
            self.today.borrow().unwrap_or_default()
        };
        let (lo, hi) = *self.range.borrow();
        self.cursor.set(start.clamp(lo, hi));
        self.popup.show();
    }

    fn pick(&self, d: Date) {
        if !self.allowed(d) {
            return;
        }
        if *self.value.get() != d {
            self.value.set(d);
        }
        self.popup.close();
        if let Some(f) = &*self.on_accepted.borrow() {
            f(d);
        }
    }

    /// Move the open calendar's day, staying in the range.
    fn move_to(&self, d: Date) {
        let (lo, hi) = *self.range.borrow();
        self.cursor.set(d.clamp(lo, hi));
    }
}

/// A button showing `value` that opens a month calendar under it. In the
/// calendar a click picks a day and the arrows at the top change month;
/// from the keyboard the arrows move by a day or a week, Page Up/Down by a
/// month, Enter or Space picks and Escape closes. Days outside
/// [`minimum`](Self::minimum)..[`maximum`](Self::maximum) are dimmed and
/// cannot be picked. An invalid `value` shows as "—" and the calendar opens
/// on [`today`](Self::today).
pub struct DatePicker {
    inner: Box<dyn Node>,
    picker: Rc<Picker>,
}

impl DatePicker {
    /// A picker writing the chosen day into `value`.
    pub fn new(value: Signal<Date>) -> Self {
        let start = *value.get();
        let picker = Rc::new(Picker {
            cursor: Signal::new(start),
            value,
            today: RefCell::new(None),
            labels: Signal::new(DateLabels::english()),
            range: RefCell::new((
                Date::new(1, 1, 1).unwrap_or_default(),
                Date::new(9999, 12, 31).unwrap_or_default(),
            )),
            popup: PopupHandle::new(),
            on_accepted: RefCell::new(None),
        });
        let (clicked, cal) = (picker.clone(), picker.clone());
        let text = picker.value.zip(&picker.labels).map(|(d, labels)| {
            if d.is_valid() {
                labels.format(*d)
            } else {
                alloc::string::String::from("—")
            }
        });
        let button = Button::new(text).on_clicked(move || {
            if clicked.popup.is_open() {
                let c = *clicked.cursor.get();
                clicked.pick(c);
            } else {
                clicked.open();
            }
        });
        let inner = PopupAnchor::new(button)
            .popup(&picker.popup, move || calendar::Calendar::new(cal.clone()));
        Self {
            inner: inner.into_node(),
            picker,
        }
    }

    /// The day the calendar marks as today and opens on when `value` is
    /// not a valid day (Lipos has no clock).
    pub fn today(self, today: Date) -> Self {
        *self.picker.today.borrow_mut() = Some(today);
        self
    }

    /// The month and weekday names and the date format.
    pub fn labels(self, labels: DateLabels) -> Self {
        self.picker.labels.set(labels);
        self
    }

    /// The earliest day that can be picked.
    pub fn minimum(self, day: Date) -> Self {
        self.picker.range.borrow_mut().0 = day;
        self
    }

    /// The latest day that can be picked.
    pub fn maximum(self, day: Date) -> Self {
        self.picker.range.borrow_mut().1 = day;
        self
    }

    /// Called with each day the user picks.
    pub fn on_accepted(self, f: impl Fn(Date) + 'static) -> Self {
        *self.picker.on_accepted.borrow_mut() = Some(Box::new(f));
        self
    }
}

impl Node for DatePicker {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.layout(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }

    fn unhandled_key(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let p = &self.picker;
        let Event::KeyPress { key, .. } = event else {
            return false;
        };
        if !p.popup.is_open() {
            return match key {
                KeyCode::Down => {
                    p.open();
                    true
                }
                _ => false,
            };
        }
        let c = *p.cursor.get();
        match key {
            KeyCode::Left => p.move_to(c.add_days(-1)),
            KeyCode::Right => p.move_to(c.add_days(1)),
            KeyCode::Up => p.move_to(c.add_days(-7)),
            KeyCode::Down => p.move_to(c.add_days(7)),
            KeyCode::PageUp => p.move_to(c.add_months(-1)),
            KeyCode::PageDown => p.move_to(c.add_months(1)),
            KeyCode::Enter | KeyCode::Space => p.pick(c),
            KeyCode::Escape => p.popup.close(),
            _ => return false,
        }
        true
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
#[path = "date_picker_tests.rs"]
mod tests;
