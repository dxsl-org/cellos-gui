// SPDX-License-Identifier: MIT OR Apache-2.0
//! `SelectableArea` — selection across the read-only text inside it.
//!
//! The area finds the widgets with [`SelectableText`] among its descendants
//! (pre-order, not looking inside one that has some) and keeps a selection
//! from an anchor to a focus, each a widget index and a text position. Drag
//! selects, a double click a word, a triple click a block; Shift+arrows,
//! Shift+Home/End move the focus; Ctrl+A selects all, Esc clears, Ctrl+C
//! copies (text joined by `\n` between widgets, or what `on_copy` returns).
//! Presses the content takes (a link) start no selection.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::widgets::text::SelectableText;

/// A place in the area's text: the `index`th selectable widget, a position
/// in its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SelPoint {
    pub index: usize,
    pub pos: usize,
}

/// What a copy would put on the clipboard, for [`SelectableArea::on_copy`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CopiedText {
    /// The selected text, widgets joined by `\n`.
    pub text: String,
    /// The same selection as source where widgets have one (Markdown: its
    /// source of the blocks touched), other widgets' text otherwise, joined
    /// by a blank line; `None` if no widget has a source form.
    pub source: Option<String>,
}

/// Maps a selection to the clipboard text; `None` copies nothing.
type CopyHook = Option<Box<dyn Fn(&CopiedText) -> Option<String>>>;

/// Read-only text selection over its content. See the module docs.
pub struct SelectableArea {
    pub(super) child: Box<dyn Node>,
    pub(super) anchor: Option<SelPoint>,
    pub(super) focus: Option<SelPoint>,
    pub(super) dragging: bool,
    pub(super) on_copy: CopyHook,
    pub(super) bounds: Rect,
}

/// The selectable widgets under `node`, in pre-order.
fn selectables<'a>(node: &'a dyn Node, out: &mut Vec<&'a dyn SelectableText>) {
    if let Some(text) = node.selectable_text() {
        out.push(text);
        return;
    }
    for i in 0..node.child_count() {
        if let Some(child) = node.child(i) {
            selectables(child, out);
        }
    }
}

impl SelectableArea {
    /// An area selecting across the read-only text in `child`.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            anchor: None,
            focus: None,
            dragging: false,
            on_copy: None,
            bounds: Rect::ZERO,
        }
    }

    /// Decides what Ctrl+C puts on the clipboard (plain text, the source,
    /// or anything else); `None` copies nothing.
    pub fn on_copy(mut self, f: impl Fn(&CopiedText) -> Option<String> + 'static) -> Self {
        self.on_copy = Some(Box::new(f));
        self
    }

    pub(super) fn texts(&self) -> Vec<&dyn SelectableText> {
        let mut out = Vec::new();
        selectables(&*self.child, &mut out);
        out
    }

    /// The place nearest `p`: the widget under it, else the last one starting
    /// above it (the first if none does).
    pub(super) fn point_at(&self, p: Point) -> Option<SelPoint> {
        let texts = self.texts();
        let index = texts
            .iter()
            .position(|t| t.text_bounds().contains(p))
            .or_else(|| texts.iter().rposition(|t| t.text_bounds().y <= p.y))
            .or((!texts.is_empty()).then_some(0))?;
        Some(SelPoint {
            index,
            pos: texts[index].hit(p),
        })
    }

    /// The selection in order, `None` if empty.
    pub(super) fn ordered(&self) -> Option<(SelPoint, SelPoint)> {
        let (a, f) = (self.anchor?, self.focus?);
        (a != f).then(|| if a < f { (a, f) } else { (f, a) })
    }

    /// Each selected widget with its selected range.
    fn ranges<'a>(
        &self,
        texts: &[&'a dyn SelectableText],
    ) -> Vec<(&'a dyn SelectableText, core::ops::Range<usize>)> {
        let Some((from, to)) = self.ordered() else {
            return Vec::new();
        };
        let last = to.index.min(texts.len().saturating_sub(1));
        (from.index..=last)
            .filter_map(|i| {
                let t = *texts.get(i)?;
                let len = t.text_len();
                let start = if i == from.index {
                    from.pos.min(len)
                } else {
                    0
                };
                let end = if i == to.index { to.pos.min(len) } else { len };
                (start < end).then_some((t, start..end))
            })
            .collect()
    }

    /// What a copy takes now.
    pub(super) fn copied(&self) -> CopiedText {
        let texts = self.texts();
        let ranges = self.ranges(&texts);
        let mut copied = CopiedText::default();
        let mut source = String::new();
        let mut any_source = false;
        for (i, (t, range)) in ranges.iter().enumerate() {
            let text = t.text_in(range.clone());
            if i > 0 {
                copied.text.push('\n');
                source.push_str("\n\n");
            }
            match t.source_in(range.clone()) {
                Some(s) => {
                    any_source = true;
                    source.push_str(&s);
                }
                None => source.push_str(&text),
            }
            copied.text.push_str(&text);
        }
        copied.source = any_source.then_some(source);
        copied
    }
}

impl Node for SelectableArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.child.layout(constraints, cx);
        self.bounds = self.child.bounds();
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn layout_in_place(&mut self, cx: &mut crate::layout::LayoutCx<'_>) -> bool {
        let moved = self.child.layout_in_place(cx);
        self.bounds = self.child.bounds();
        moved
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        crate::node::translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
        let texts = self.texts();
        let fill = cx.theme.accent().with_alpha(90);
        let mut boxes = Vec::new();
        for (t, range) in self.ranges(&texts) {
            t.selection_rects(range, &mut boxes);
        }
        for b in boxes.into_iter().filter_map(|b| b.intersect(&self.bounds)) {
            cx.canvas.fill_rect(b, fill);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if let Event::KeyPress { key, modifiers } = event {
            let cmd = modifiers.ctrl || modifiers.logo;
            if self.child.event(event, cx) {
                return true;
            }
            return self.key(*key, modifiers.shift, cmd, cx);
        }
        // The content first: a press on a link is the link's.
        if self.child.event(event, cx) {
            return true;
        }
        self.pointer(event, cx)
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn draws_focus_ring(&self) -> bool {
        false
    }

    /// The highlight it paints over its content follows the text.
    fn paints_over_children(&self) -> bool {
        false
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}
