// SPDX-License-Identifier: MIT OR Apache-2.0
//! The month calendar a [`DatePicker`](super::DatePicker) opens: a title
//! with month arrows, the weekday names, and six weeks of days.

extern crate alloc;
use alloc::{format, rc::Rc, vec::Vec};

use super::Picker;
use crate::canvas::{Paint, Radii};
use crate::date::{days_in_month, Date};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

const CELL: f32 = 32.0;
const PAD: f32 = 8.0;
const NAMES_H: f32 = 24.0;

pub(super) struct Calendar {
    picker: Rc<Picker>,
    bounds: Rect,
}

impl Calendar {
    pub(super) fn new(picker: Rc<Picker>) -> Self {
        Self {
            picker,
            bounds: Rect::ZERO,
        }
    }

    fn title_row(&self) -> Rect {
        let b = self.bounds;
        Rect::new(b.x + PAD, b.y + PAD, 7.0 * CELL, CELL)
    }

    /// The column of the month's first day.
    fn offset(&self, month: Date) -> i32 {
        let first = self.picker.labels.get().first_weekday;
        (month.first_of_month().weekday() - first).rem_euclid(7)
    }

    /// The cell of `day` of the shown month.
    fn cell(&self, month: Date, day: i32) -> Rect {
        let i = self.offset(month) + day - 1;
        let top = self.bounds.y + PAD + CELL + NAMES_H;
        Rect::new(
            self.bounds.x + PAD + (i % 7) as f32 * CELL,
            top + (i / 7) as f32 * CELL,
            CELL,
            CELL,
        )
    }

    fn day_at(&self, p: Point) -> Option<Date> {
        let m = *self.picker.cursor.get();
        (1..=days_in_month(m.year, m.month))
            .find(|&d| self.cell(m, d).contains(p))
            .map(|day| Date { day, ..m })
    }
}

impl Node for Calendar {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = Size::new(
            7.0 * CELL + 2.0 * PAD,
            CELL + NAMES_H + 6.0 * CELL + 2.0 * PAD,
        );
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let b = self.bounds;
        cx.canvas
            .fill_round_rect(b, Radii::all(8.0), &Paint::from(theme.surface()));
        cx.canvas
            .stroke_round_rect(b, Radii::all(8.0), 1.0, &Paint::from(theme.border()));
        let p = &self.picker;
        let labels = p.labels.get();
        let m = *p.cursor.get();
        let line_h = cx.line_height();
        let centred = |cx: &mut RenderCtx<'_>, r: Rect, text: &str, color| {
            let w = cx.measure(text);
            let at = Point::new(r.x + (r.w - w) * 0.5, r.y + (r.h - line_h) * 0.5);
            cx.draw_text(at, text, color);
        };
        let title = self.title_row();
        let name = &labels.months[(m.month - 1).clamp(0, 11) as usize];
        centred(
            cx,
            title,
            &format!("{name} {}", m.year),
            theme.text_primary(),
        );
        let arrow = |x| Rect::new(x, title.y, CELL, CELL);
        centred(cx, arrow(title.x), "‹", theme.text_primary());
        centred(cx, arrow(title.x + 6.0 * CELL), "›", theme.text_primary());
        for col in 0..7 {
            let r = Rect::new(title.x + col as f32 * CELL, title.y + CELL, CELL, NAMES_H);
            let wd = &labels.weekdays[((labels.first_weekday + col) % 7) as usize];
            centred(cx, r, wd, theme.text_secondary());
        }
        let (value, today) = (*p.value.get(), *p.today.borrow());
        for day in 1..=days_in_month(m.year, m.month) {
            let d = Date { day, ..m };
            let r = self.cell(m, day);
            let inner = Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h - 4.0);
            if d == value {
                cx.canvas.fill_round_rect(
                    inner,
                    Radii::all(6.0),
                    &Paint::from(theme.list_selected_bg()),
                );
            }
            if d == m {
                cx.canvas.stroke_round_rect(
                    inner,
                    Radii::all(6.0),
                    1.5,
                    &Paint::from(theme.accent()),
                );
            }
            let color = if !p.allowed(d) {
                theme.text_secondary().with_alpha(110)
            } else if Some(d) == today {
                theme.accent()
            } else {
                theme.text_primary()
            };
            centred(cx, r, &format!("{day}"), color);
        }
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Event::MousePress {
            pos,
            button: MouseButton::Left,
        } = event
        else {
            return false;
        };
        if !self.bounds.contains(*pos) {
            return false;
        }
        let p = &self.picker;
        let title = self.title_row();
        let m = *p.cursor.get();
        if Rect::new(title.x, title.y, CELL, CELL).contains(*pos) {
            p.move_to(m.add_months(-1));
        } else if Rect::new(title.x + 6.0 * CELL, title.y, CELL, CELL).contains(*pos) {
            p.move_to(m.add_months(1));
        } else if let Some(d) = self.day_at(*pos) {
            p.pick(d);
        }
        true
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds;
        alloc::vec![self
            .picker
            .cursor
            .subscribe(move || region.borrow_mut().mark(b))]
    }
}
