// SPDX-License-Identifier: MIT OR Apache-2.0
//! Switch — an on/off toggle drawn as a sliding knob, with an optional label.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

const TRACK_W: f32 = 36.0;
const TRACK_H: f32 = 20.0;
const KNOB: f32 = 14.0;
const LABEL_GAP: f32 = 8.0;

/// An on/off switch: a click, Space or Enter flips `checked`, then
/// `on_toggled` gets the new state. The same state as a
/// [`Checkbox`](super::Checkbox), for settings that take effect at once.
pub struct Switch {
    focus: Option<crate::FocusHandle>,
    pub(crate) checked: Value<bool>,
    pub(crate) label: Value<String>,
    on_toggle: Option<Box<dyn Fn(bool)>>,
    bounds: Cell<Rect>,
}

impl Switch {
    /// An unlabelled switch bound to `checked`.
    pub fn new(checked: impl Into<Value<bool>>) -> Self {
        Self {
            focus: None,
            checked: checked.into(),
            label: Value::constant(String::new()),
            on_toggle: None,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Label shown right of the switch.
    pub fn label(mut self, s: impl Into<Value<String>>) -> Self {
        self.label = s.into();
        self
    }

    /// Callback fired with the new state after every flip.
    pub fn on_toggled(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn flip(&self) -> bool {
        let on = !*self.checked.get();
        self.checked.set(on);
        if let Some(cb) = &self.on_toggle {
            cb(on);
        }
        true
    }
}

impl Node for Switch {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let label = self.label.get();
        let text_w = if label.is_empty() {
            0.0
        } else {
            LABEL_GAP + cx.font.measure(&label)
        };
        let size = constraints.constrain(Size::new(
            2.0 + TRACK_W + text_w + 2.0,
            cx.theme
                .metrics()
                .row_height
                .max(cx.font.line_height() + 4.0),
        ));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let on = *self.checked.get();
        let track = Rect::new(b.x + 2.0, b.y + (b.h - TRACK_H) * 0.5, TRACK_W, TRACK_H);
        let round = Radii::all(TRACK_H * 0.5);
        let fill = if on {
            cx.theme.accent()
        } else {
            cx.theme.slider_track()
        };
        cx.canvas.fill_round_rect(track, round, &Paint::from(fill));
        cx.canvas
            .stroke_round_rect(track, round, 1.0, &Paint::from(cx.theme.border()));
        let inset = (TRACK_H - KNOB) * 0.5;
        let x = if on {
            track.x + TRACK_W - inset - KNOB
        } else {
            track.x + inset
        };
        let knob = Rect::new(x, track.y + inset, KNOB, KNOB);
        cx.canvas.fill_round_rect(
            knob,
            Radii::all(KNOB * 0.5),
            &Paint::from(cx.theme.surface()),
        );

        let label = self.label.get();
        if !label.is_empty() {
            let lx = track.x + TRACK_W + LABEL_GAP;
            let ly = b.y + (b.h - cx.line_height()) * 0.5;
            let color = cx.theme.text_primary();
            cx.draw_text(Point::new(lx, ly.max(b.y)), &label, color);
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn activate(&mut self) -> bool {
        self.flip()
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                self.flip()
            }
            Event::KeyPress {
                key: crate::event::KeyCode::Space,
                ..
            } => self.flip(),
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
        handles.push(self.checked.subscribe(move || r.borrow_mut().mark(bounds)));
        handles.push(
            self.label
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles
    }
}

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use core::cell::RefCell;

    use super::*;
    use crate::event::KeyCode;
    use crate::signal::Signal;
    use crate::testing::Harness;

    #[test]
    fn a_click_space_or_enter_flips_it_and_reports_once_each() {
        let on = Signal::new(false);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let sw = Switch::new(on.clone())
            .label("Wi-Fi")
            .on_toggled(move |v| s.borrow_mut().push(v));
        let mut h = Harness::new(sw, (200, 40));
        let off = h.frame();
        h.click(10.0, 10.0);
        assert!(*on.get());
        assert!(h.frame() != off, "the knob moved");
        h.press(KeyCode::Space);
        h.press(KeyCode::Enter);
        assert_eq!(*seen.borrow(), [true, false, true]);
        h.click(190.0, 10.0);
        assert_eq!(seen.borrow().len(), 3, "outside the switch and its label");
    }
}
