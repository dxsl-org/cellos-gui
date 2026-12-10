// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Markdown` — a document rendered from Markdown source.
//!
//! The source is parsed into blocks and each block is laid out on its own (see
//! `block_layout`). An edit re-parses once, in the dirty pass, and lays out
//! only the changed blocks; when the document keeps its size that is a
//! repaint. Paint skips blocks outside the clip.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::block_layout::{link_in, relayout, LaidBlock};
use super::paint::paint_blocks;
use super::parse::{parse, MarkdownBlock};
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;
use crate::widgets::text::wrap::font_px;
use crate::widgets::text::{link_press, LinkHandler, LinkPress};

/// Parsed blocks, their layout and what it was made for.
#[derive(Default)]
struct Doc {
    blocks: Vec<MarkdownBlock>,
    laid: Vec<LaidBlock>,
    width: f32,
    px: f32,
    /// The source changed since `blocks` was parsed.
    stale: bool,
    size: Size,
    /// Blocks laid out so far (tests count re-layouts).
    wraps: u32,
}

impl Doc {
    /// Bring the layout up to date for `source` at `(width, px)`.
    fn update(&mut self, source: &str, width: f32, px: f32, font: &mut FontContext) {
        let same_key = self.width == width && self.px == px;
        if !self.stale && same_key {
            return;
        }
        let blocks = if self.stale {
            parse(source)
        } else {
            core::mem::take(&mut self.blocks)
        };
        let old = if self.stale {
            &self.blocks[..]
        } else {
            &blocks[..]
        };
        let laid = core::mem::take(&mut self.laid);
        let (laid, size) = relayout(
            old,
            laid,
            &blocks,
            same_key,
            width,
            px,
            font,
            &mut self.wraps,
        );
        (self.blocks, self.laid, self.size) = (blocks, laid, size);
        (self.width, self.px, self.stale) = (width, px, false);
    }
}

/// Re-parses an edited source at the cached width; asks for a layout only when
/// the document's size changed.
struct SourceMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    source: WeakSignal<String>,
    doc: Rc<RefCell<Doc>>,
}

impl Measure for SourceMeasure {
    fn changed(&self, font: &mut FontContext) -> bool {
        let Some(source) = self.source.upgrade() else {
            return false;
        };
        let mut doc = self.doc.borrow_mut();
        let before = doc.size;
        let (width, px) = (doc.width, doc.px);
        doc.update(&source.get(), width, px, font);
        doc.size != before
    }
}

/// Markdown document: headings, paragraphs, lists, code, quotes and rules.
pub struct Markdown {
    pub(crate) source: Value<String>,
    font_scale: f32,
    on_link: LinkHandler,
    /// URL of the link under the last press, until the release.
    pressed_link: Option<String>,
    bounds: Rect,
    doc: Rc<RefCell<Doc>>,
}

impl Markdown {
    /// A document rendering `source` at font scale 1.0, with no link handler.
    pub fn new(source: impl Into<Value<String>>) -> Self {
        Self {
            source: source.into(),
            font_scale: 1.0,
            on_link: None,
            pressed_link: None,
            bounds: Rect::ZERO,
            doc: Rc::new(RefCell::new(Doc {
                stale: true,
                ..Doc::default()
            })),
        }
    }

    /// Body text size relative to the app font (headings scale with it).
    pub fn font_scale(mut self, scale: f32) -> Self {
        self.font_scale = scale;
        self
    }

    /// Called with the URL of a link when it is clicked (left release over the
    /// link it was pressed on). The handler may change the source.
    pub fn on_link(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_link = Some(Box::new(f));
        self
    }

    #[cfg(test)]
    pub(crate) fn block_layouts(&self) -> u32 {
        self.doc.borrow().wraps
    }

    /// Reads the block-layout count after the widget moved into a tree.
    #[cfg(test)]
    pub(crate) fn block_layout_counter(&self) -> impl Fn() -> u32 {
        let doc = self.doc.clone();
        move || doc.borrow().wraps
    }
}

impl Node for Markdown {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let px = font_px(cx.font.size_px() * self.font_scale, cx.font.size_px());
        let mut doc = self.doc.borrow_mut();
        doc.update(&self.source.get(), constraints.max.w, px, cx.font);
        let size = constraints.constrain(doc.size);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let doc = self.doc.borrow();
        paint_blocks(&doc.blocks, &doc.laid, self.bounds, doc.px, cx);
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Some(on_link) = &self.on_link else {
            return false;
        };
        let (doc, origin) = (&self.doc, self.bounds.origin());
        let find = |pos| {
            let doc = doc.borrow();
            link_in(&doc.blocks, &doc.laid, origin, pos).map(String::from)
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
        let doc = self.doc.clone();
        let probe: Rc<dyn Measure> = Rc::new(SourceMeasure {
            source: self.source.downgrade(),
            doc: self.doc.clone(),
        });
        let h = self.source.subscribe(move || {
            doc.borrow_mut().stale = true;
            region.borrow_mut().mark_measure(rect, probe.clone());
        });
        alloc::vec![h]
    }
}
