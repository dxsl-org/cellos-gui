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

use super::block_layout::{link_in, Body};
use super::code::CodeStyle;
use super::doc::Doc;
use super::flatten::Piece;
use super::paint::{copy_button, paint_blocks};
use super::parse::IncrementalDoc;
use super::source::MarkdownSource;
use crate::canvas::Bitmap;
use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx, MouseButton};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::platform::CursorIcon;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;
use crate::widgets::text::paragraph::font_px;
use crate::widgets::text::{link_press, LinkHandler, LinkPress};

/// Called with a code block's text when its copy button is clicked.
type CopyHandler = Option<Box<dyn Fn(&str)>>;

/// Pixels a code block or table moves per line of sideways scroll.
const SCROLL_STEP: f32 = 40.0;

/// Re-parses an edited source at the cached width; asks for a layout only when
/// the document's size changed.
struct SourceMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: Option<WeakSignal<String>>,
    source: Rc<RefCell<IncrementalDoc>>,
    doc: Rc<RefCell<Doc>>,
    region: DirtyRegion,
    /// The widget's bounds when it subscribed.
    rect: Rect,
    /// The widget's node path when it subscribed.
    path: Option<Vec<usize>>,
}

impl Measure for SourceMeasure {
    fn node_path(&self) -> Option<&[usize]> {
        self.path.as_deref()
    }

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
        doc.update(&self.source, text.as_ref(), width, px, font.fonts());
        if doc.size != before {
            return true; // a layout repaints everything
        }
        // Same size: repaint from the first changed block down.
        if let Some(y) = doc.changed_from {
            let r = self.rect;
            self.region
                .borrow_mut()
                .mark(Rect::new(r.x, r.y + y, r.w, (doc.size.h - y).max(0.0)));
        }
        false
    }
}

/// Markdown document (CommonMark + GitHub tables, task lists, strikethrough,
/// autolinks and footnotes): code blocks and tables wider than the widget
/// scroll sideways; images and code colours come from the app's hooks.
///
/// Footnotes render as on GitHub: a reference is a superscript number (by
/// order of first reference), and the notes are listed at the end under a
/// divider, each ending in a back link `↩`.
pub struct Markdown {
    /// The app's text when built with [`Markdown::new`], copied into `source`
    /// when it changes.
    text: Option<Value<String>>,
    pub(super) source: MarkdownSource,
    font_scale: Value<f32>,
    on_link: LinkHandler,
    on_code_copy: CopyHandler,
    /// URL of the link under the last press, until the release.
    pressed_link: Option<String>,
    pub(super) bounds: Rect,
    pub(super) doc: Rc<RefCell<Doc>>,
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
            on_code_copy: None,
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
    /// A footnote reference reports `#fn-<n>` and its back link
    /// `#fnref-<n>` (`n`: the number shown); the widget does not scroll to
    /// them itself.
    pub fn on_link(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_link = Some(Box::new(f));
        self
    }

    /// Colours code blocks: called with the fence's language (empty if none)
    /// and the code, returns byte ranges of the code and their style. Results
    /// are cached per block (up to 256), so a block is highlighted again only
    /// when its code changes (while a reply streams: the open one); ranges that overlap, cross a character or run past the code are
    /// skipped.
    pub fn highlighter(
        self,
        f: impl Fn(&str, &str) -> Vec<(core::ops::Range<usize>, CodeStyle)> + 'static,
    ) -> Self {
        self.doc.borrow_mut().hooks.highlighter = Some(Rc::new(f));
        self
    }

    /// Supplies images: called once per source as written (any scheme: the
    /// app decides what to load), returns its bitmap, `None` until loaded.
    /// A box with the alt text stands in until then; a loaded bitmap lays
    /// out only its own block again. Without a resolver images show as
    /// their alt text box.
    pub fn image_resolver(self, f: impl Fn(&str) -> Value<Option<Bitmap>> + 'static) -> Self {
        self.doc.borrow_mut().hooks.resolver = Some(Rc::new(f));
        self
    }

    /// Shows a copy button on code blocks; a click calls `f` with the code.
    pub fn on_code_copy(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_code_copy = Some(Box::new(f));
        self
    }

    /// Scrolls the code block or table under `pos` sideways by `dx` pixels;
    /// true if it moved.
    fn scroll_sideways(&mut self, pos: Point, dx: f32, cx: &EventCx<'_>) -> bool {
        let mut doc = self.doc.borrow_mut();
        let b = self.bounds;
        let Some(laid) = doc.laid.iter_mut().find(|l| {
            let top = b.y + l.y;
            pos.y >= top && pos.y < top + l.size.h && l.max_scroll() > 0.0
        }) else {
            return false;
        };
        let to = (laid.scroll_x - dx).clamp(0.0, laid.max_scroll());
        if to == laid.scroll_x {
            return false;
        }
        laid.scroll_x = to;
        cx.repaint(Rect::new(b.x, b.y + laid.y, laid.size.w, laid.size.h));
        true
    }

    /// The code of the block whose copy button is at `pos`.
    fn copy_target(&self, pos: Point) -> Option<String> {
        let doc = self.doc.borrow();
        let b = self.bounds;
        doc.pieces.iter().zip(&doc.laid).find_map(|(piece, l)| {
            let rect = Rect::new(b.x, b.y + l.y, l.size.w.min(b.w), l.size.h);
            match (piece, &l.body) {
                (Piece::Code { text, .. }, Body::Code { .. })
                    if copy_button(rect, doc.px).contains(pos) =>
                {
                    Some(text.clone())
                }
                _ => None,
            }
        })
    }

    #[cfg(test)]
    pub(crate) fn highlight_counter(&self) -> impl Fn() -> u32 {
        let doc = self.doc.clone();
        move || doc.borrow().hooks.highlights_run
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
        doc.update(
            self.source.doc(),
            text,
            constraints.max.w,
            px,
            cx.font.fonts(),
        );
        let size = constraints.constrain(doc.size);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.parts = super::access::blocks(&self.doc.borrow(), self.bounds);
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        true
    }

    fn selectable_text(&self) -> Option<&dyn crate::widgets::SelectableText> {
        Some(self)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let doc = self.doc.borrow();
        paint_blocks(
            &doc.pieces,
            &doc.laid,
            self.bounds,
            doc.px,
            self.on_code_copy.is_some(),
            cx,
        );
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match *event {
            Event::Scroll {
                pos, delta_x, unit, ..
            } if delta_x != 0.0 && self.bounds.contains(pos) => {
                return self.scroll_sideways(pos, unit.to_pixels(delta_x, SCROLL_STEP), cx);
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.on_code_copy.is_some() => {
                if let Some(code) = self.copy_target(pos) {
                    if let Some(f) = &self.on_code_copy {
                        f(&code);
                    }
                    return true;
                }
            }
            _ => {}
        }
        let (doc, origin) = (&self.doc, self.bounds.origin());
        let find = |pos| {
            let doc = doc.borrow();
            link_in(&doc.pieces, &doc.laid, origin, pos).map(String::from)
        };
        if let Event::MouseMove { pos } = *event {
            if self.on_link.is_some() && self.bounds.contains(pos) && find(pos).is_some() {
                cx.set_cursor(CursorIcon::Pointer);
            }
            return false;
        }
        let Some(on_link) = &self.on_link else {
            return false;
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
            region: region.clone(),
            rect,
            path: region.borrow().subscribing_path(),
        });
        let region_scale = region.clone();
        let region_image = region.clone();
        let loaded = self.doc.borrow().hooks.loaded.clone();
        // An image loaded: its block is laid out again on the next layout.
        let wake: Rc<dyn Fn()> = Rc::new(move || {
            loaded.set(true);
            let mut region = region_image.borrow_mut();
            region.mark(rect);
            region.request_layout();
        });
        self.doc.borrow_mut().hooks.watch_images(wake);
        let mark = move || {
            doc.borrow_mut().stale = true;
            region.borrow_mut().queue_measure(probe.clone());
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
