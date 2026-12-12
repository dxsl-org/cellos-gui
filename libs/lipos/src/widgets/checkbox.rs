// SPDX-License-Identifier: MIT OR Apache-2.0
//! Checkbox — toggleable boolean widget with optional text label.

extern crate alloc;
use crate::canvas::{Paint, Radii};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use lipos_raster::CONTROL_RADIUS;

/// Total widget height in pixels.
const HEIGHT: f32 = 24.0;
/// Side length of the toggle box.
const BOX_SIZE: f32 = 16.0;
/// Stroke width of the check mark, in pixels.
const CHECK_WIDTH: f32 = 2.0;
/// Horizontal gap between box right edge and label text.
const LABEL_GAP: f32 = 6.0;

/// Boolean toggle with a checkmark glyph and an optional text label.
///
/// Clicking anywhere in the widget bounds inverts `checked`.
/// `on_toggled` fires after the state change with the new value.
pub struct Checkbox {
    focus: Option<crate::FocusHandle>,
    /// Current checked state.
    pub(crate) checked: Value<bool>,
    /// Label shown to the right of the box. Empty string hides the label.
    pub(crate) label: Value<String>,
    on_toggle: Option<Box<dyn Fn(bool)>>,
    bounds_cache: Cell<Rect>,
}

impl Checkbox {
    /// An unlabelled checkbox bound to `checked`, with no toggle callback.
    pub fn new(checked: impl Into<Value<bool>>) -> Self {
        Self {
            focus: None,
            checked: checked.into(),
            label: Value::constant(String::new()),
            on_toggle: None,
            bounds_cache: Cell::new(Rect::ZERO),
        }
    }

    /// Label shown next to the box.
    pub fn label(mut self, s: impl Into<Value<String>>) -> Self {
        self.label = s.into();
        self
    }

    /// Callback fired with the new `bool` value after every toggle.
    pub fn on_toggled(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl Checkbox {
    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }
}

impl Node for Checkbox {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        // As wide as the box and its label, like a button: in a row it leaves
        // the rest of the line to its siblings.
        let label = self.label.get();
        let text_w = if label.is_empty() {
            0.0
        } else {
            LABEL_GAP + cx.font.measure(&label)
        };
        let size = constraints.constrain(Size {
            w: 2.0 + BOX_SIZE + text_w + 2.0,
            h: HEIGHT.max(cx.font.line_height() + 4.0),
        });
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds_cache.get();

        // Vertically center the box within the widget height.
        let box_y = b.y + (b.h - BOX_SIZE) * 0.5;
        let box_rect = Rect {
            x: b.x + 2.0,
            y: box_y,
            w: BOX_SIZE,
            h: BOX_SIZE,
        };

        cx.canvas.fill_round_rect(
            box_rect,
            Radii::all(CONTROL_RADIUS as f32),
            &Paint::from(cx.theme.input_bg()),
        );
        cx.canvas.stroke_round_rect(
            box_rect,
            Radii::all(CONTROL_RADIUS as f32),
            1.0,
            &Paint::from(cx.theme.border()),
        );

        // Checkmark: two round-ended strokes (✓) when checked
        if *self.checked.get() {
            let check = cx.theme.check_color();
            let (x0, y0) = (box_rect.x, box_rect.y);
            let (x1, y1) = (x0 + box_rect.w, y0 + box_rect.h);
            // Left segment: bottom-left corner towards center-bottom
            let start = Point::new(x0 + 3.5, y0 + BOX_SIZE * 0.5);
            let mid = Point::new(x0 + BOX_SIZE * 0.4, y1 - 4.0);
            // Right segment: center-bottom up to top-right
            let end = Point::new(x1 - 3.5, y0 + 4.0);
            cx.canvas.stroke_line(start, mid, CHECK_WIDTH, check);
            cx.canvas.stroke_line(mid, end, CHECK_WIDTH, check);
        }

        // Label text (if non-empty)
        let label = self.label.get();
        if !label.is_empty() {
            let lx = b.x + 2.0 + BOX_SIZE + LABEL_GAP;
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
        let new_val = !*self.checked.get();
        self.checked.set(new_val);
        if let Some(cb) = &self.on_toggle {
            cb(new_val);
        }
        true
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let b = self.bounds_cache.get();

        let toggled = match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => true,
            Event::TouchBegin { pos, .. } if b.contains(*pos) => true,
            _ => false,
        };

        if toggled {
            let new_val = !*self.checked.get();
            self.checked.set(new_val);
            if let Some(cb) = &self.on_toggle {
                cb(new_val);
            }
        }

        toggled
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let bounds = self.bounds_cache.get();
        let region2 = region.clone();
        let h1 = self.checked.subscribe(move || {
            region.borrow_mut().mark(bounds);
        });
        // A new label may need another width.
        let h2 = self
            .label
            .subscribe(move || region2.borrow_mut().request_layout());
        handles.extend([h1, h2]);
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::Checkbox;

    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, lines, paint_node, strokes, text_color};

    #[test]
    fn a_checkbox_leaves_the_rest_of_a_row_to_a_growing_field() {
        use crate::layout::{Constraints, Point, Size};
        use crate::node::Node;
        use crate::prelude::*;
        let mut row = FlexBox::row()
            .item(FlexItem::grow(
                TextEdit::new(Signal::new(alloc::string::String::new())),
                1.0,
            ))
            .child(Checkbox::new(true).label("On"));
        let mut fonts = crate::font_context::FontContext::default();
        let mut cx = crate::layout::LayoutCx::new(&mut fonts);
        row.layout(
            Constraints::new(Point::ZERO, Size::new(400.0, 100.0)),
            &mut cx,
        );
        let field = Node::child(&row, 0).unwrap().bounds();
        let check = Node::child(&row, 1).unwrap().bounds();
        assert!(check.w < 80.0, "the checkbox hugs its label: {}", check.w);
        assert!(
            field.w > 300.0,
            "the field grows into the rest: {}",
            field.w
        );
    }

    #[test]
    fn box_check_and_label_use_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut cb = Checkbox::new(true).label("Wi-Fi");
            let buf = paint_node(&mut cb, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0].1, theme.input_bg());
            assert_eq!(strokes(&buf), [theme.border()]);
            assert_eq!(lines(&buf), [theme.check_color(); 2]);
            assert_eq!(text_color(&buf, "Wi-Fi"), Some(theme.text_primary()));
        }
    }
}
