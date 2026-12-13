// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Markdown` — a document rendered from Markdown source.
//!
//! The source is parsed into blocks (re-parsing only the open tail after an
//! append, see `IncrementalDoc`), flattened into pieces, and each piece is
//! laid out on its own (see `block_layout`). An edit is handled once, in the
//! dirty pass, and lays out only the changed pieces; when the document keeps
//! its size that is a repaint. Paint skips pieces outside the clip.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::block_layout::{link_in, relayout, LaidBlock};
use super::flatten::{flatten, Piece};
use super::paint::paint_blocks;
use super::parse::IncrementalDoc;
use super::source::MarkdownSource;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle, WeakSignal};
use crate::value::Value;
use crate::widgets::text::paragraph::font_px;
use crate::widgets::text::{link_press, LinkHandler, LinkPress};

/// Flattened blocks, their layout and what it was made for.
#[derive(Default)]
struct Doc {
    pieces: Vec<Piece>,
    /// Index of the first piece of each top-level block.
    starts: Vec<usize>,
    /// `IncrementalDoc::generation` the pieces were flattened from.
    seen: u64,
    laid: Vec<LaidBlock>,
    width: f32,
    px: f32,
    /// The app's text changed since it was copied into the source.
    stale: bool,
    size: Size,
    /// Pieces laid out so far (tests count re-layouts).
    wraps: u32,
}

impl Doc {
    /// Bring the layout up to date with `source` (first copying `text` into
    /// it if that changed) at `(width, px)`.
    fn update(
        &mut self,
        source: &RefCell<IncrementalDoc>,
        text: Option<&Signal<String>>,
        width: f32,
        px: f32,
        font: &mut FontContext,
    ) {
        let mut source = source.borrow_mut();
        if core::mem::take(&mut self.stale) {
            if let Some(text) = text {
                source.set(&text.get());
            }
        }
        source.update();
        let generation = source.generation();
        let same_key = self.width == width && self.px == px;
        if generation == self.seen && same_key {
            return;
        }
        // Top-level blocks `from..old_end` became `from..new_end`; after one
        // missed update every block is flattened again.
        let blocks = source.blocks();
        let (from, new_end, old_end) = if generation == self.seen {
            let n = self.starts.len();
            (n, n, n)
        } else if generation == self.seen + 1 {
            let changed = source.changed();
            (
                changed.start,
                changed.end,
                changed.start + source.replaced(),
            )
        } else {
            (0, blocks.len(), self.starts.len())
        };
        let piece = |i: usize| self.starts.get(i).copied().unwrap_or(self.pieces.len());
        let (piece_from, piece_end) = (piece(from), piece(old_end));
        let (mut mid, mut mid_starts) = (Vec::new(), Vec::new());
        flatten(&blocks[from..new_end], &mut mid, &mut mid_starts);
        let grown = mid.len() as isize - (piece_end - piece_from) as isize;
        let new_mid = mid.len();
        let old_mid: Vec<Piece> = self.pieces.splice(piece_from..piece_end, mid).collect();
        let rest: Vec<usize> = self.starts.drain(old_end..).collect();
        self.starts.truncate(from);
        self.starts
            .extend(mid_starts.into_iter().map(|s| s + piece_from));
        self.starts
            .extend(rest.into_iter().map(|s| (s as isize + grown) as usize));
        let tail = self.pieces.len() - piece_from - new_mid;
        let laid = core::mem::take(&mut self.laid);
        let (laid, size) = relayout(
            (piece_from, &old_mid, tail),
            laid,
            &self.pieces,
            same_key,
            width,
            px,
            font,
            &mut self.wraps,
        );
        (self.laid, self.size, self.seen) = (laid, size, generation);
        (self.width, self.px) = (width, px);
    }
}

/// Re-parses an edited source at the cached width; asks for a layout only when
/// the document's size changed.
struct SourceMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: Option<WeakSignal<String>>,
    source: Rc<RefCell<IncrementalDoc>>,
    doc: Rc<RefCell<Doc>>,
}

impl Measure for SourceMeasure {
    fn changed(&self, font: &mut FontContext) -> bool {
        let text = match &self.text {
            Some(weak) => match weak.upgrade() {
                Some(text) => Some(text),
                None => return false,
            },
            None => None,
        };
        let mut doc = self.doc.borrow_mut();
        let before = doc.size;
        let (width, px) = (doc.width, doc.px);
        doc.update(&self.source, text.as_ref(), width, px, font);
        doc.size != before
    }
}

/// Markdown document: headings, paragraphs, lists, code, quotes and rules
/// (tables, task boxes and images show as text for now).
pub struct Markdown {
    /// The app's text when built with [`Markdown::new`], copied into `source`
    /// when it changes.
    text: Option<Value<String>>,
    source: MarkdownSource,
    font_scale: Value<f32>,
    on_link: LinkHandler,
    /// URL of the link under the last press, until the release.
    pressed_link: Option<String>,
    bounds: Rect,
    doc: Rc<RefCell<Doc>>,
}

impl Markdown {
    /// A document rendering `source` at font scale 1.0, with no link handler.
    /// A changed source re-parses only from the first open block when its
    /// text before that block is unchanged (a streamed reply).
    pub fn new(source: impl Into<Value<String>>) -> Self {
        Self::build(Some(source.into()), MarkdownSource::default())
    }

    /// A document rendering a shared [`MarkdownSource`]; appends to it
    /// re-parse and lay out only the open tail, without copying the text.
    pub fn from_source(source: &MarkdownSource) -> Self {
        Self::build(None, source.clone())
    }

    fn build(text: Option<Value<String>>, source: MarkdownSource) -> Self {
        Self {
            text,
            source,
            font_scale: Value::constant(1.0),
            on_link: None,
            pressed_link: None,
            bounds: Rect::ZERO,
            doc: Rc::new(RefCell::new(Doc {
                stale: true,
                ..Doc::default()
            })),
        }
    }

    /// Body text size relative to the app font (headings scale with it): a
    /// constant or a signal (a chat's font-size setting) that lays the
    /// document out again when it changes, without touching other widgets.
    pub fn font_scale(mut self, scale: impl Into<Value<f32>>) -> Self {
        self.font_scale = scale.into();
        self
    }

    /// Called with the URL of a link when it is clicked (left release over the
    /// link it was pressed on). The handler may change the source. The URL is
    /// as written, any scheme included (`javascript:` too): the app decides.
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
        let scale = *self.font_scale.get();
        let px = font_px(cx.font.size_px() * scale, cx.font.size_px());
        let mut doc = self.doc.borrow_mut();
        let text = self.text.as_deref();
        doc.update(self.source.doc(), text, constraints.max.w, px, cx.font);
        let size = constraints.constrain(doc.size);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let doc = self.doc.borrow();
        paint_blocks(&doc.pieces, &doc.laid, self.bounds, doc.px, cx);
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Some(on_link) = &self.on_link else {
            return false;
        };
        let (doc, origin) = (&self.doc, self.bounds.origin());
        let find = |pos| {
            let doc = doc.borrow();
            link_in(&doc.pieces, &doc.laid, origin, pos).map(String::from)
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
            text: self.text.as_ref().map(|t| t.downgrade()),
            source: self.source.doc().clone(),
            doc: self.doc.clone(),
        });
        let region_scale = region.clone();
        let mark = move || {
            doc.borrow_mut().stale = true;
            region.borrow_mut().mark_measure(rect, probe.clone());
        };
        let h = match &self.text {
            Some(text) => text.subscribe(mark),
            None => self.source.subscribe(mark),
        };
        // A new scale changes every block's size: lay out again.
        let resize = self.font_scale.subscribe(move || {
            let mut region = region_scale.borrow_mut();
            region.mark(rect);
            region.request_layout();
        });
        alloc::vec![h, resize]
    }
}
