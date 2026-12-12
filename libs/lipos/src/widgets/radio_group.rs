// SPDX-License-Identifier: MIT OR Apache-2.0
//! RadioGroup — one choice among a few options, each a round button with a
//! label.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Between options of a horizontal group.
const H_GAP: f32 = 16.0;

/// The options of `options`, one selected (`selected`, `-1` for none). A
/// click picks an option; the group is one stop in the Tab order, where the
/// arrow keys move the choice (wrapping) and `on_selected` gets each new
/// index.
pub struct RadioGroup {
    focus: Option<crate::FocusHandle>,
    pub(crate) selected: Value<i32>,
    pub(crate) options: Value<Vec<String>>,
    horizontal: bool,
    on_select: Option<Box<dyn Fn(i32)>>,
    bounds: Cell<Rect>,
    /// Each option's hit area, from the last layout.
    rows: Vec<Rect>,
}

impl RadioGroup {
    /// The `options`, stacked, with `selected` chosen.
    pub fn new(selected: impl Into<Value<i32>>, options: impl Into<Value<Vec<String>>>) -> Self {
        Self {
            focus: None,
            selected: selected.into(),
            options: options.into(),
            horizontal: false,
            on_select: None,
            bounds: Cell::new(Rect::ZERO),
            rows: Vec::new(),
        }
    }

    /// Put the options side by side.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    /// Callback fired with the index the user picked.
    pub fn on_selected(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn pick(&self, index: i32) -> bool {
        if index != *self.selected.get() {
            self.selected.set(index);
            if let Some(cb) = &self.on_select {
                cb(index);
            }
        }
        true
    }
}

impl Node for RadioGroup {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        let row_h = m.row_height.max(cx.font.line_height() + 4.0);
        let origin = constraints.origin;
        self.rows.clear();
        let (mut x, mut y, mut w) = (origin.x, origin.y, 0.0_f32);
        for option in self.options.get().iter() {
            let ow = 2.0 + m.indicator_size + m.label_gap + cx.font.measure(option) + 2.0;
            self.rows.push(Rect::new(x, y, ow, row_h));
            if self.horizontal {
                x += ow + H_GAP;
                w = x - H_GAP - origin.x;
            } else {
                y += row_h;
                w = w.max(ow);
            }
        }
        let h = if self.horizontal { row_h } else { y - origin.y };
        let size = constraints.constrain(Size::new(w, h));
        self.bounds.set(Rect::from_origin_size(origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let selected = *self.selected.get();
        let options = self.options.get();
        let m = cx.theme.metrics();
        let (d, edge) = (m.indicator_size, cx.theme.shape().border_width);
        for (i, (row, option)) in self.rows.iter().zip(options.iter()).enumerate() {
            let dot = Rect::new(row.x + 2.0, row.y + (row.h - d) * 0.5, d, d);
            let round = Radii::all(d * 0.5);
            cx.canvas
                .fill_round_rect(dot, round, &Paint::from(cx.theme.input_bg()));
            cx.canvas
                .stroke_round_rect(dot, round, edge, &Paint::from(cx.theme.border()));
            if i as i32 == selected {
                // The selected mark fills the middle half of the dot.
                let inset = d * 0.25;
                let inner = Rect::new(dot.x + inset, dot.y + inset, d * 0.5, d * 0.5);
                cx.canvas.fill_round_rect(
                    inner,
                    Radii::all(d * 0.25),
                    &Paint::from(cx.theme.check_color()),
                );
            }
            let ly = row.y + (row.h - cx.line_height()) * 0.5;
            let color = cx.theme.text_primary();
            cx.draw_text(Point::new(dot.x + d + m.label_gap, ly), option, color);
        }
    }

    fn is_focusable(&self) -> bool {
        !self.rows.is_empty()
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let count = self.rows.len() as i32;
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => {
                match self.rows.iter().position(|r| r.contains(*pos)) {
                    Some(i) => self.pick(i as i32),
                    None => false,
                }
            }
            Event::KeyPress { key, .. } if count > 0 => {
                let current = *self.selected.get();
                let next = match key {
                    KeyCode::Down | KeyCode::Right if current < 0 => 0,
                    KeyCode::Down | KeyCode::Right => (current + 1) % count,
                    KeyCode::Up | KeyCode::Left if current <= 0 => count - 1,
                    KeyCode::Up | KeyCode::Left => current - 1,
                    _ => return false,
                };
                self.pick(next)
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let bounds = self.bounds.get();
        let r = region.clone();
        handles.push(self.selected.subscribe(move || r.borrow_mut().mark(bounds)));
        handles.push(
            self.options
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles
    }
}

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use alloc::vec;
    use core::cell::RefCell;

    use super::*;
    use crate::prelude::*;
    use crate::testing::Harness;

    fn options() -> Vec<String> {
        vec![
            String::from("Telex"),
            String::from("VNI"),
            String::from("VIQR"),
        ]
    }

    #[test]
    fn a_click_picks_an_option_and_arrows_move_the_choice_round() {
        let chosen = Signal::new(-1);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let group =
            RadioGroup::new(chosen.clone(), options()).on_selected(move |i| s.borrow_mut().push(i));
        let mut h = Harness::new(group, (200, 100));
        h.frame();
        h.click(10.0, 24.0 + 10.0); // the second row
        assert_eq!(*chosen.get(), 1);
        h.press(KeyCode::Down);
        h.press(KeyCode::Down);
        assert_eq!(*chosen.get(), 0, "Down wraps from the last to the first");
        h.press(KeyCode::Up);
        assert_eq!(*chosen.get(), 2, "Up wraps from the first to the last");
        h.click(10.0, 10.0);
        h.click(10.0, 10.0);
        assert_eq!(
            *seen.borrow(),
            [1, 2, 0, 2, 0],
            "a pick of the chosen option is not reported"
        );
    }

    #[test]
    fn the_group_is_one_tab_stop() {
        let a = Signal::new(0);
        let root = crate::column![RadioGroup::new(a.clone(), options()), Button::new("Next")];
        let mut h = Harness::new(root, (200, 120));
        h.frame();
        h.press(KeyCode::Tab);
        h.press(KeyCode::Down);
        assert_eq!(*a.get(), 1, "Tab entered the group");
        h.press(KeyCode::Tab);
        h.press(KeyCode::Down);
        assert_eq!(*a.get(), 1, "the next Tab left it for the button");
    }
}
