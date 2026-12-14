// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RichText` — styled spans laid out as a paragraph, with link presses.
//!
//! The layout is cached for the width and font size it was made for. A change
//! of the spans (or of the font size) lays out once, in the dirty pass: when
//! the text keeps its size only the widget is repainted, otherwise a layout
//! follows.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::paragraph::Paragraph;
use super::selection::SelectableText;
use super::span::TextSpan;
use super::LinkHandler;
use super::{link_press, LinkPress};
use crate::canvas::Color;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;

/// The last layout and what it was made for.
#[derive(Default)]
struct WrapCache {
    width: f32,
    px: f32,
    /// The spans changed since `wrapped` was made.
    stale: bool,
    wrapped: Paragraph,
    /// Layouts made so far (tests count them).
    wraps: u32,
}

/// Lays changed spans out again at the cached width; asks for a layout only
/// when the paragraph's size changed.
struct SpanMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    spans: WeakSignal<Vec<TextSpan>>,
    cache: Rc<RefCell<WrapCache>>,
    line_spacing: f32,
    /// The widget's node path when it subscribed.
    path: Option<alloc::vec::Vec<usize>>,
}

impl Measure for SpanMeasure {
    fn node_path(&self) -> Option<&[usize]> {
        self.path.as_deref()
    }

    fn changed(&self, font: &mut FontContext) -> bool {
        let Some(spans) = self.spans.upgrade() else {
            return false;
        };
        let mut cache = self.cache.borrow_mut();
        let fresh = Paragraph::new(
            &spans.get(),
            cache.width,
            self.line_spacing,
            cache.px,
            font.fonts(),
        );
        let resized = fresh.size != cache.wrapped.size;
        cache.wrapped = fresh;
        cache.stale = false;
        cache.wraps += 1;
        resized
    }
}

/// Wrapped, styled text. `spans` is a constant, a shared `Signal` or a
/// `Computed`.
pub struct RichText {
    pub(crate) spans: Value<Vec<TextSpan>>,
    line_spacing: f32,
    /// Colour of spans without their own; `None` uses the theme's `text_primary`.
    color: Option<Color>,
    /// Size of spans without their own; `None` uses the app's text size.
    font_size: Option<Value<f32>>,
    on_link: LinkHandler,
    /// URL of the link under the last press, until the release.
    pressed_link: Option<String>,
    bounds: Rect,
    cache: Rc<RefCell<WrapCache>>,
}

impl RichText {
    /// Wrapped text of `spans` with 4 px line spacing and no link handler.
    pub fn new(spans: impl Into<Value<Vec<TextSpan>>>) -> Self {
        Self {
            spans: spans.into(),
            line_spacing: 4.0,
            color: None,
            font_size: None,
            on_link: None,
            pressed_link: None,
            bounds: Rect::ZERO,
            cache: Rc::new(RefCell::new(WrapCache {
                stale: true,
                ..WrapCache::default()
            })),
        }
    }

    /// Extra space between rows, in pixels (default 4).
    pub fn line_spacing(mut self, spacing: f32) -> Self {
        self.line_spacing = spacing;
        self
    }

    /// Colour of spans without their own, replacing the theme's `text_primary`.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Size in pixels of spans without their own, instead of the app's text
    /// size: a constant or a signal (a chat's font-size setting) that lays the
    /// text out again when it changes, without touching other widgets.
    pub fn font_size(mut self, px: impl Into<Value<f32>>) -> Self {
        self.font_size = Some(px.into());
        self
    }

    /// Called with the URL of a link span when it is clicked (left release
    /// over the link it was pressed on). The handler may change the spans.
    pub fn on_link(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_link = Some(Box::new(f));
        self
    }

    #[cfg(test)]
    pub(crate) fn wraps(&self) -> u32 {
        self.cache.borrow().wraps
    }
}

impl Node for RichText {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let app_px = cx.font.size_px();
        let px = self.font_size.as_ref().map_or(app_px, |v| *v.get());
        let width = constraints.max.w;
        let mut cache = self.cache.borrow_mut();
        if cache.stale || cache.width != width || cache.px != px {
            let spans = self.spans.get();
            cache.wrapped = Paragraph::new(&spans, width, self.line_spacing, px, cx.font.fonts());
            (cache.width, cache.px, cache.stale) = (width, px, false);
            cache.wraps += 1;
        }
        let size = constraints.constrain(cache.wrapped.size);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Label);
        node.label = super::plain_text(&self.spans.get());
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        true
    }

    fn selectable_text(&self) -> Option<&dyn SelectableText> {
        Some(self)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let fallback = self.color.unwrap_or_else(|| cx.theme.text_primary());
        let cache = self.cache.borrow();
        let spans = self.spans.get();
        cache
            .wrapped
            .paint(&spans, self.bounds.origin(), fallback, true, cx);
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Some(on_link) = &self.on_link else {
            return false;
        };
        let (cache, spans, origin) = (&self.cache, &self.spans, self.bounds.origin());
        let find = |pos| {
            let spans = spans.get();
            cache
                .borrow()
                .wrapped
                .link_at(&spans, origin, pos)
                .map(String::from)
        };
        match link_press(event, self.bounds, &mut self.pressed_link, find) {
            LinkPress::Fire(url) => {
                on_link(&url);
                true
            }
            LinkPress::Consumed => true,
            LinkPress::Ignored => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let rect = self.bounds;
        let cache = self.cache.clone();
        let probe: Rc<dyn Measure> = Rc::new(SpanMeasure {
            spans: self.spans.downgrade(),
            cache: self.cache.clone(),
            line_spacing: self.line_spacing,
            path: region.borrow().subscribing_path(),
        });
        let marks = region.clone();
        let h = self.spans.subscribe(move || {
            cache.borrow_mut().stale = true;
            marks.borrow_mut().mark_measure(rect, probe.clone());
        });
        let mut handles = alloc::vec![h];
        if let Some(size) = &self.font_size {
            // A new size changes the paragraph's size: lay out again.
            handles.push(size.subscribe(move || {
                let mut region = region.borrow_mut();
                region.mark(rect);
                region.request_layout();
            }));
        }
        handles
    }
}

impl SelectableText for RichText {
    fn text_len(&self) -> usize {
        self.spans.get().iter().map(|s| s.text.len()).sum()
    }

    fn text_bounds(&self) -> Rect {
        self.bounds
    }

    fn hit(&self, p: Point) -> usize {
        let o = self.bounds.origin();
        self.cache
            .borrow()
            .wrapped
            .hit(Point::new(p.x - o.x, p.y - o.y))
    }

    fn selection_rects(&self, range: core::ops::Range<usize>, out: &mut Vec<Rect>) {
        let from = out.len();
        self.cache.borrow().wrapped.selection_rects(range, out);
        let o = self.bounds.origin();
        for r in &mut out[from..] {
            *r = r.offset(o.x, o.y);
        }
    }

    fn text_in(&self, range: core::ops::Range<usize>) -> String {
        self.cache
            .borrow()
            .wrapped
            .text_in(&self.spans.get(), range)
    }
}
