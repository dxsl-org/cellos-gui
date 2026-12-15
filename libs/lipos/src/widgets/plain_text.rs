// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Text`: text from a constant, a `Signal<String>` or a `Computed`, in a
//! [`TextStyle`], aligned in its box, wrapped or elided to fit.

use crate::canvas::{Color, Radii};
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::text::{
    FontFamily, FontWeight, HorizontalAlignment, LayoutOptions, TextDirection, TextLayout,
    TextOverflow, TextStyle, TextWrap, VerticalAlignment,
};
use crate::value::Value;

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

/// How a `Text` lays its lines out; shared with its re-measure probe.
#[derive(Default)]
struct Shape {
    style: TextStyle,
    /// `None`: each line at its start, the left or (right to left) right.
    halign: Option<HorizontalAlignment>,
    valign: VerticalAlignment,
    wrap: TextWrap,
    overflow: TextOverflow,
    width: Option<Length>,
    height: Option<Length>,
}

impl Shape {
    fn options(&self, font: &FontContext, max_width: f32) -> LayoutOptions {
        LayoutOptions {
            max_width,
            wrap: self.wrap == TextWrap::WordWrap,
            elide: self.overflow == TextOverflow::Elide,
            ..font.options(&self.style)
        }
    }

    /// The lines of `text` and the box they ask for within `max`.
    fn measure(&self, text: &str, font: &FontContext, max: Size) -> (TextLayout, Size) {
        let width_limit = match self.width {
            Some(w) => w.resolve(max.w, max.w),
            None => max.w,
        };
        let layout = font.fonts().layout(text, &self.options(font, width_limit));
        let w = self
            .width
            .map_or(layout.width, |w| w.resolve(max.w, layout.width));
        let h = self
            .height
            .map_or(layout.height, |h| h.resolve(max.h, layout.height));
        (layout, Size::new(w, h))
    }
}

/// Re-measures a text signal after it changed; reports a layout only when the
/// text asks for a different size than the last layout gave it.
struct TextMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: WeakSignal<String>,
    shape: Rc<Shape>,
    /// The size the text asked for at the last layout and the room it had.
    laid_out: Rc<Cell<(Size, Size)>>,
    /// The widget's node path when it subscribed.
    path: Option<alloc::vec::Vec<usize>>,
}

impl Measure for TextMeasure {
    fn node_path(&self) -> Option<&[usize]> {
        self.path.as_deref()
    }

    fn changed(&self, font: &mut FontContext) -> bool {
        let (size, room) = self.laid_out.get();
        self.text
            .upgrade()
            .is_some_and(|text| self.shape.measure(&text.get(), font, room).1 != size)
    }
}

/// Text display widget.
///
/// `text` is a constant, a shared `Signal<String>` or a `Computed<String>`;
/// setting the signal from anywhere repaints the text on the next tick.
///
/// ```
/// use lipos::prelude::*;
///
/// let title = Text::new("Settings")
///     .font_size(24.0)
///     .font_weight(FontWeight::SemiBold)
///     .horizontal_alignment(HorizontalAlignment::Center)
///     .overflow(TextOverflow::Elide);
/// # let _ = title;
/// ```
pub struct Text {
    pub(crate) text: Value<String>,
    /// Text colour; `None` uses the theme's `text_primary`.
    pub(crate) color: Option<Value<Color>>,
    shape: Rc<Shape>,
    bounds: Rect,
    laid_out: Rc<Cell<(Size, Size)>>,
}

impl Text {
    /// Text in the app's font and size and the theme's `text_primary`.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            text: text.into(),
            color: None,
            shape: Rc::new(Shape::default()),
            bounds: Rect::ZERO,
            laid_out: Rc::new(Cell::new((Size::ZERO, Size::ZERO))),
        }
    }

    fn shape(mut self, f: impl FnOnce(&mut Shape)) -> Self {
        f(Rc::get_mut(&mut self.shape).expect("styled while building"));
        self
    }

    /// Text colour (a constant or a signal to follow), replacing the theme's
    /// `text_primary`.
    pub fn color(mut self, color: impl Into<Value<Color>>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Every style setting at once.
    pub fn style(self, style: TextStyle) -> Self {
        self.shape(|s| s.style = style)
    }

    /// Size in pixels.
    pub fn font_size(self, px: f32) -> Self {
        self.shape(|s| s.style.size = Some(px))
    }

    /// Weight (the nearest face).
    pub fn font_weight(self, weight: FontWeight) -> Self {
        self.shape(|s| s.style.weight = weight)
    }

    /// Slanted.
    pub fn font_italic(self, italic: bool) -> Self {
        self.shape(|s| s.style.italic = italic)
    }

    /// Family: `"ui"`, `"mono"` or a registered font name.
    pub fn font_family(self, family: impl Into<FontFamily>) -> Self {
        let family = family.into();
        self.shape(|s| s.style.family = family)
    }

    /// Pixels added after every character.
    pub fn letter_spacing(self, px: f32) -> Self {
        self.shape(|s| s.style.letter_spacing = px)
    }

    /// Paragraph direction (default: from each paragraph's first strong
    /// character, so Hebrew and Arabic read right to left).
    pub fn direction(self, direction: TextDirection) -> Self {
        self.shape(|s| s.style.direction = direction)
    }

    /// Where lines sit across the box (default: where they start, the left,
    /// or the right for a right-to-left paragraph).
    pub fn horizontal_alignment(self, align: HorizontalAlignment) -> Self {
        self.shape(|s| s.halign = Some(align))
    }

    /// Where the lines sit down the box.
    pub fn vertical_alignment(self, align: VerticalAlignment) -> Self {
        self.shape(|s| s.valign = align)
    }

    /// Break lines to fit the width.
    pub fn wrap(self, wrap: TextWrap) -> Self {
        self.shape(|s| s.wrap = wrap)
    }

    /// Shorten lines that do not fit with `…`.
    pub fn overflow(self, overflow: TextOverflow) -> Self {
        self.shape(|s| s.overflow = overflow)
    }

    /// Width of the box (default: the text's own width).
    pub fn width(self, width: impl Into<Length>) -> Self {
        let width = width.into();
        self.shape(|s| s.width = Some(width))
    }

    /// Height of the box (default: the text's own height).
    pub fn height(self, height: impl Into<Length>) -> Self {
        let height = height.into();
        self.shape(|s| s.height = Some(height))
    }
}

impl Node for Text {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let (_, desired) = self
            .shape
            .measure(&self.text.get(), cx.font, constraints.max);
        self.laid_out.set((desired, constraints.max));
        let size = constraints.constrain(desired);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let (_, desired) = self
            .shape
            .measure(&self.text.get(), cx.font, constraints.max);
        constraints.constrain(desired)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Label);
        node.label.clone_from(&self.text.get());
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        let color = self
            .color
            .as_ref()
            .map_or_else(|| cx.theme.text_primary(), |c| *c.get());
        let layout = cx
            .font
            .fonts()
            .layout(&self.text.get(), &self.shape.options(cx.font, b.w));
        let free = |room: f32, used: f32, at: f32| (room - used).max(0.0) * at;
        let down = match self.shape.valign {
            VerticalAlignment::Top => 0.0,
            VerticalAlignment::Center => 0.5,
            VerticalAlignment::Bottom => 1.0,
        };
        let across = |rtl: bool| match self.shape.halign {
            Some(HorizontalAlignment::Left) => 0.0,
            Some(HorizontalAlignment::Center) => 0.5,
            Some(HorizontalAlignment::Right) => 1.0,
            None => f32::from(u8::from(rtl)),
        };
        let mut y = b.y + free(b.h, layout.height, down);
        // Text wider than the laid-out bounds stays inside them: a repaint of
        // just these bounds must be able to erase everything this drew.
        cx.canvas.push_clip(b, Radii::ZERO);
        for line in &layout.lines {
            let x = b.x + free(b.w, line.run.width, across(line.run.is_rtl()));
            cx.draw_run(Point::new(x, y), &line.run, color);
            y += layout.line_height;
        }
        cx.canvas.pop_clip();
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let rect = self.bounds;
        let probe: Rc<dyn Measure> = Rc::new(TextMeasure {
            text: self.text.downgrade(),
            shape: self.shape.clone(),
            laid_out: self.laid_out.clone(),
            path: region.borrow().subscribing_path(),
        });
        let mut handles = alloc::vec::Vec::new();
        if let Some(color) = &self.color {
            let region = region.clone();
            handles.push(color.subscribe(move || region.borrow_mut().mark(rect)));
        }
        handles.push(self.text.subscribe(move || {
            region.borrow_mut().mark_measure(rect, probe.clone());
        }));
        handles
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use super::Text;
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
            let mut label = Text::new("Status");
            let buf = paint_node(&mut label, theme);
            assert_eq!(text_color(&buf, "Status"), Some(theme.text_primary()));

            let red = Color::rgb(200, 0, 0);
            let mut label = Text::new("Status").color(red);
            let buf = paint_node(&mut label, theme);
            assert_eq!(text_color(&buf, "Status"), Some(red));
        }
    }

    #[test]
    fn signal_update_marks_the_label_bounds_dirty() {
        let text = Signal::new(alloc::string::String::from("idle"));
        let mut label = Text::new(text.clone());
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
        let mut label = Text::new(text);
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

#[cfg(test)]
#[path = "plain_text_style_tests.rs"]
mod style_tests;
