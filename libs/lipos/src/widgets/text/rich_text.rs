// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RichText` — styled spans with word wrapping and link presses.
//!
//! The wrap is cached for the width and font size it was made for. A change of
//! the spans re-wraps once, in the dirty pass: when the text still fits the
//! same size only the widget is repainted, otherwise a layout follows.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::span::TextSpan;
use super::wrap::{paint_words, wrap, Wrapped};
use super::LinkHandler;
use super::{link_at, link_press, LinkPress};
use crate::canvas::Color;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;

/// The last wrap and what it was made for.
#[derive(Default)]
struct WrapCache {
    width: f32,
    px: f32,
    /// The spans changed since `wrapped` was made.
    stale: bool,
    wrapped: Wrapped,
    /// Wraps made so far (tests count re-wraps).
    wraps: u32,
}

/// Re-wraps changed spans at the cached width; asks for a layout only when the
/// wrapped size changed.
struct SpanMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    spans: WeakSignal<Vec<TextSpan>>,
    cache: Rc<RefCell<WrapCache>>,
    line_spacing: f32,
}

impl Measure for SpanMeasure {
    fn changed(&self, font: &mut FontContext) -> bool {
        let Some(spans) = self.spans.upgrade() else {
            return false;
        };
        let mut cache = self.cache.borrow_mut();
        let fresh = wrap(&spans.get(), cache.width, self.line_spacing, cache.px, font);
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
        let (width, px) = (constraints.max.w, cx.font.size_px());
        let mut cache = self.cache.borrow_mut();
        if cache.stale || cache.width != width || cache.px != px {
            cache.wrapped = wrap(&self.spans.get(), width, self.line_spacing, px, cx.font);
            (cache.width, cache.px, cache.stale) = (width, px, false);
            cache.wraps += 1;
        }
        let size = constraints.constrain(cache.wrapped.size);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let fallback = self.color.unwrap_or_else(|| cx.theme.text_primary());
        let cache = self.cache.borrow();
        let spans = self.spans.get();
        paint_words(
            &cache.wrapped.words,
            &spans,
            self.bounds.origin(),
            fallback,
            cx,
        );
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Some(on_link) = &self.on_link else {
            return false;
        };
        let (cache, spans, origin) = (&self.cache, &self.spans, self.bounds.origin());
        let find = |pos| {
            let spans = spans.get();
            link_at(&cache.borrow().wrapped.words, &spans, origin, pos).map(String::from)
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
        });
        let h = self.spans.subscribe(move || {
            cache.borrow_mut().stale = true;
            region.borrow_mut().mark_measure(rect, probe.clone());
        });
        alloc::vec![h]
    }
}
