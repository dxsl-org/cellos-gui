// SPDX-License-Identifier: MIT
//! Label v2 — text widget driven by a `Signal<String>`.

use crate::canvas::Color;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Rect, Size};
use crate::node::ViNode;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

/// Re-measures a text signal after it changed; reports a layout only when the
/// text asks for a different size than the last layout gave it.
struct TextMeasure {
    text: Signal<String>,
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
        Self::desired(&self.text.get(), font) != self.laid_out.get()
    }
}

/// Text display widget.
///
/// `text` is a `Signal<String>` — call `signal.set()` from anywhere to update
/// the displayed text. The app runner will repaint on the next tick.
pub struct Label {
    pub text: Signal<String>,
    /// Text colour; `None` uses the theme's `text_primary`.
    pub color: Option<Color>,
    bounds: Rect,
    /// Size the text asked for at the last layout.
    laid_out: Rc<Cell<Size>>,
}

impl Label {
    pub fn new(text: Signal<String>) -> Self {
        Self {
            text,
            color: None,
            bounds: Rect::ZERO,
            laid_out: Rc::new(Cell::new(Size::ZERO)),
        }
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

impl ViNode for Label {
    fn layout(&mut self, constraints: Constraints, font: &mut FontContext) -> Size {
        let desired = TextMeasure::desired(&self.text.get(), font);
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
        cx.draw_text(pos, &self.text.get(), color);
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let rect = self.bounds;
        let probe: Rc<dyn Measure> = Rc::new(TextMeasure {
            text: self.text.clone(),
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
    use crate::node::ViNode;
    use crate::node_widgets::style::test_support::{paint_node, text_color};
    use crate::signal::Signal;
    use crate::theme::{ViTheme, DARK_THEME, LIGHT_THEME};

    #[test]
    fn text_follows_the_theme_unless_overridden() {
        for theme in [&LIGHT_THEME as &dyn ViTheme, &DARK_THEME] {
            let mut label = Label::new(Signal::new("Status".into()));
            let buf = paint_node(&mut label, theme);
            assert_eq!(text_color(&buf, "Status"), Some(theme.text_primary()));

            let red = Color::rgb(200, 0, 0);
            let mut label = Label::new(Signal::new("Status".into())).with_color(red);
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
            &mut crate::font_context::FontContext::default(),
        );
        let dirty = Rc::new(RefCell::new(DirtyRect::new()));
        let _handles = label.collect_dirty_handles(Rc::clone(&dirty));

        text.set(alloc::string::String::from("ready"));

        assert_eq!(dirty.borrow_mut().take(), Some(label.bounds()));
    }
}
