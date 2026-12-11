// SPDX-License-Identifier: MIT OR Apache-2.0
//! TimePicker — a field of hour and minute (and AM/PM) set by keys, typing
//! or the wheel.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::date::Time;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

const PAD: f32 = 8.0;

/// A field showing `value` as hour and minute — `09 : 05`, or `9 : 05 AM`
/// with [`twelve_hour`](Self::twelve_hour). One part is active: a click or
/// Left/Right picks it, Up/Down or the wheel step it (around, without
/// carrying into the other part), and two typed digits set it (one digit
/// and a pause is fine: the next part's digit starts over). `a`/`p` set AM
/// or PM.
pub struct TimePicker {
    value: Signal<Time>,
    twelve: bool,
    part: Cell<usize>,
    /// A first digit typed into the active part, waiting for a second.
    typed: Cell<Option<i32>>,
    focused: Cell<bool>,
    bounds: Rect,
    parts: Vec<Rect>,
}

impl TimePicker {
    /// A picker editing `value`.
    pub fn new(value: Signal<Time>) -> Self {
        Self {
            value,
            twelve: false,
            part: Cell::new(0),
            typed: Cell::new(None),
            focused: Cell::new(false),
            bounds: Rect::ZERO,
            parts: Vec::new(),
        }
    }

    /// Show 1–12 with AM/PM instead of 0–23.
    pub fn twelve_hour(mut self) -> Self {
        self.twelve = true;
        self
    }

    fn texts(&self) -> Vec<String> {
        let t = *self.value.get();
        if self.twelve {
            let h = (t.hour + 11) % 12 + 1;
            let half = if t.hour < 12 { "AM" } else { "PM" };
            alloc::vec![format!("{h:>2}"), format!("{:02}", t.minute), half.into()]
        } else {
            alloc::vec![format!("{:02}", t.hour), format!("{:02}", t.minute)]
        }
    }

    fn set(&self, t: Time) {
        if *self.value.get() != t {
            self.value.set(t);
        }
    }

    /// Step the active part by `by`, around its own range.
    fn step(&self, by: i32) {
        let t = *self.value.get();
        let next = match self.part.get() {
            0 => Time {
                hour: (t.hour + by).rem_euclid(24),
                ..t
            },
            1 => Time {
                minute: (t.minute + by).rem_euclid(60),
                ..t
            },
            _ => Time {
                hour: (t.hour + 12) % 24,
                ..t
            },
        };
        self.set(next);
    }

    fn digit(&self, n: i32) {
        let t = *self.value.get();
        let (value, done) = match self.typed.take() {
            Some(first) => (first * 10 + n, true),
            None => (n, false),
        };
        let next = match self.part.get() {
            0 if self.twelve => {
                let h = value % 12;
                Time::new(if t.hour >= 12 { h + 12 } else { h }, t.minute)
            }
            0 => Time::new(value, t.minute),
            1 => Time::new(t.hour, value),
            _ => None,
        };
        match next {
            Some(next) => {
                self.set(next);
                if !done {
                    self.typed.set(Some(n));
                }
            }
            // Out of range as two digits: the second starts over.
            None if done => self.digit(n),
            None => {}
        }
    }
}

impl Node for TimePicker {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let h = cx.font.line_height() + 12.0;
        let colon = cx.font.measure(" : ");
        let digits = cx.font.measure("00") + 4.0;
        let o = constraints.origin;
        let mut x = o.x + PAD;
        let mut parts = Vec::new();
        for i in 0..if self.twelve { 3 } else { 2 } {
            let w = if i == 2 {
                cx.font.measure("PM") + 4.0
            } else {
                digits
            };
            parts.push(Rect::new(x, o.y + 4.0, w, h - 8.0));
            x += w + if i == 0 { colon } else { 6.0 };
        }
        self.parts = parts;
        let size = constraints.constrain(Size::new(x - 6.0 + PAD - o.x, h));
        self.bounds = Rect::from_origin_size(o, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let b = self.bounds;
        let (bg, border) = if self.focused.get() {
            (theme.input_focused_bg(), theme.input_focused_border())
        } else {
            (theme.input_bg(), theme.border())
        };
        cx.canvas
            .fill_round_rect(b, Radii::all(4.0), &Paint::from(bg));
        cx.canvas
            .stroke_round_rect(b, Radii::all(4.0), 1.0, &Paint::from(border));
        let line_h = cx.line_height();
        for (i, (r, text)) in self.parts.iter().zip(self.texts()).enumerate() {
            if self.focused.get() && i == self.part.get() {
                cx.canvas.fill_round_rect(
                    *r,
                    Radii::all(3.0),
                    &Paint::from(theme.list_selected_bg()),
                );
            }
            let at = Point::new(r.x + 2.0, r.y + (r.h - line_h) * 0.5);
            cx.draw_text(at, &text, theme.text_primary());
            if i == 0 {
                let colon = Point::new(r.x + r.w, at.y);
                cx.draw_text(colon, " : ", theme.text_secondary());
            }
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let n = self.parts.len();
        let hit = |p: Point| {
            self.parts
                .iter()
                .position(|r| p.x < r.x + r.w)
                .unwrap_or(n - 1)
        };
        let handled = match event {
            Event::Focus | Event::Blur => {
                self.focused.set(matches!(event, Event::Focus));
                self.typed.set(None);
                cx.repaint(self.bounds);
                return false;
            }
            Event::MousePress { pos, .. } if self.bounds.contains(*pos) => {
                self.part.set(hit(*pos));
                self.typed.set(None);
                true
            }
            Event::Scroll { pos, delta_y, .. } if self.bounds.contains(*pos) && *delta_y != 0.0 => {
                self.part.set(hit(*pos));
                self.step(if *delta_y > 0.0 { 1 } else { -1 });
                true
            }
            Event::KeyPress { key, .. } => match key {
                KeyCode::Left if self.part.get() > 0 => {
                    self.part.set(self.part.get() - 1);
                    true
                }
                KeyCode::Right if self.part.get() + 1 < n => {
                    self.part.set(self.part.get() + 1);
                    true
                }
                KeyCode::Up => {
                    self.step(1);
                    true
                }
                KeyCode::Down => {
                    self.step(-1);
                    true
                }
                _ => return false,
            },
            Event::Char(c) => {
                if let Some(n) = c.to_digit(10) {
                    self.digit(n as i32);
                } else if self.twelve && matches!(c, 'a' | 'A' | 'p' | 'P') {
                    let t = *self.value.get();
                    let pm = matches!(c, 'p' | 'P');
                    if (t.hour >= 12) != pm {
                        self.set(Time {
                            hour: (t.hour + 12) % 24,
                            ..t
                        });
                    }
                } else {
                    return false;
                }
                true
            }
            _ => return false,
        };
        if handled {
            if !matches!(event, Event::Char(_)) {
                self.typed.set(None);
            }
            cx.repaint(self.bounds);
        }
        handled
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds;
        alloc::vec![self.value.subscribe(move || region.borrow_mut().mark(b))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    fn harness(p: TimePicker) -> Harness {
        let mut h = Harness::new(p, (200, 60));
        h.frame();
        h.click(12.0, 10.0);
        h
    }

    #[test]
    fn keys_step_each_part_around_without_carrying() {
        let value = Signal::new(Time {
            hour: 23,
            minute: 59,
        });
        let mut h = harness(TimePicker::new(value.clone()));
        h.press(KeyCode::Up);
        assert_eq!(
            *value.get(),
            Time {
                hour: 0,
                minute: 59
            }
        );
        h.press(KeyCode::Right);
        h.press(KeyCode::Up);
        assert_eq!(*value.get(), Time { hour: 0, minute: 0 });
    }

    #[test]
    fn typed_digits_set_the_part_and_bad_pairs_start_over() {
        let value = Signal::new(Time::default());
        let mut h = harness(TimePicker::new(value.clone()));
        h.type_text("07");
        assert_eq!(value.get().hour, 7);
        h.press(KeyCode::Right);
        h.type_text("45");
        assert_eq!(
            *value.get(),
            Time {
                hour: 7,
                minute: 45
            }
        );
        h.press(KeyCode::Left);
        h.type_text("29");
        assert_eq!(value.get().hour, 9, "29 is no hour: 9 starts over");
    }

    #[test]
    fn twelve_hours_show_and_set_am_and_pm() {
        let value = Signal::new(Time {
            hour: 0,
            minute: 30,
        });
        let mut h = harness(TimePicker::new(value.clone()).twelve_hour());
        h.type_text("p");
        assert_eq!(value.get().hour, 12);
        h.type_text("11");
        assert_eq!(value.get().hour, 23);
        h.type_text("a");
        assert_eq!(value.get().hour, 11);
    }
}
