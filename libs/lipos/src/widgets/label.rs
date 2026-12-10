// SPDX-License-Identifier: MIT OR Apache-2.0
//! Label v2 — text widget driven by a `Signal<String>`.

use crate::canvas::Color;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

/// Re-measures a text signal after it changed; reports a layout only when the
/// text asks for a different size than the last layout gave it.
struct TextMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: WeakSignal<String>,
    laid_out: Rc<Cell<Size>>,
}

impl TextMeasure {
    fn desired(text: &str, font: &mut FontContext) -> Size {
        Size {
            w: font.measure(text),
            h: font.line_height(),
        }
    }
}

impl Measure for TextMeasure {
    fn changed(&self, font: &mut FontContext) -> bool {
        self.text
            .upgrade()
            .is_some_and(|text| Self::desired(&text.get(), font) != self.laid_out.get())
    }
}

/// Text display widget.
///
/// `text` is a constant, a shared `Signal<String>` or a `Computed<String>`;
/// setting the signal from anywhere repaints the label on the next tick.
pub struct Label {
    pub(crate) text: Value<String>,
    /// Text colour; `None` uses the theme's `text_primary`.
    pub(crate) color: Option<Color>,
    bounds: Rect,
    /// Size the text asked for at the last layout.
    laid_out: Rc<Cell<Size>>,
}

impl Label {
    /// A label showing `text` in the theme's `text_primary`.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            text: text.into(),
            color: None,
            bounds: Rect::ZERO,
            laid_out: Rc::new(Cell::new(Size::ZERO)),
        }
    }

    /// Text colour, replacing the theme's `text_primary`.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

impl Node for Label {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let desired = TextMeasure::desired(&self.text.get(), cx.font);
        self.laid_out.set(desired);
        let size = constraints.constrain(desired);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let pos = crate::layout::Point::new(self.bounds.x, self.bounds.y);
        let color = self.color.unwrap_or_else(|| cx.theme.text_primary());
        // Text wider than the laid-out bounds stays inside them: a repaint of
        // just these bounds must be able to erase everything this drew.
        cx.canvas.clip_push(self.bounds);
        cx.draw_text(pos, &self.text.get(), color);
        cx.canvas.clip_pop();
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let rect = self.bounds;
        let probe: Rc<dyn Measure> = Rc::new(TextMeasure {
            text: self.text.downgrade(),
            laid_out: self.laid_out.clone(),
        });
        let h = self.text.subscribe(move || {
            region.borrow_mut().mark_measure(rect, probe.clone());
        });
        alloc::vec![h]
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use super::Label;
    use alloc::rc::Rc;
    use core::cell::RefCell;

    use crate::canvas::Color;
    use crate::dirty::DirtyRect;
    use crate::layout::{Constraints, Size};
    use crate::node::Node;
    use crate::signal::Signal;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{paint_node, text_color};

    #[test]
    fn text_follows_the_theme_unless_overridden() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut label = Label::new("Status");
            let buf = paint_node(&mut label, theme);
            assert_eq!(text_color(&buf, "Status"), Some(theme.text_primary()));

            let red = Color::rgb(200, 0, 0);
            let mut label = Label::new("Status").color(red);
            let buf = paint_node(&mut label, theme);
            assert_eq!(text_color(&buf, "Status"), Some(red));
        }
    }

    #[test]
    fn signal_update_marks_the_label_bounds_dirty() {
        let text = Signal::new(alloc::string::String::from("idle"));
        let mut label = Label::new(text.clone());
        label.layout(
            Constraints::root(Size::new(80.0, 24.0)),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        let dirty = Rc::new(RefCell::new(DirtyRect::new()));
        let _handles = label.collect_dirty_handles(Rc::clone(&dirty));

        text.set(alloc::string::String::from("ready"));

        assert_eq!(dirty.borrow_mut().take(), Some(label.bounds()));
    }

    #[test]
    fn a_dropped_label_frees_its_text_signal() {
        let text = Signal::new(alloc::string::String::from("SENSORS"));
        let weak = text.downgrade();
        let mut label = Label::new(text);
        let dirty = Rc::new(RefCell::new(DirtyRect::new()));
        // Each relayout re-subscribes a measure probe to the label's own text.
        for _ in 0..3 {
            drop(label.collect_dirty_handles(Rc::clone(&dirty)));
        }
        let handles = label.collect_dirty_handles(Rc::clone(&dirty));
        drop(handles);
        drop(label);
        assert!(weak.upgrade().is_none(), "probe kept the signal alive");
    }
}
