// SPDX-License-Identifier: MIT OR Apache-2.0
//! Work scoped to what changed: damage rectangles, scroll blits, boundary
//! relayout and scoped subscriptions — each must draw what a full repaint
//! draws.

extern crate alloc;
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Canvas, Color, FramebufferCanvas};
use crate::dirty::{DirtyRect, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::testing::Harness;
use crate::widgets::{FlexBox, Markdown, MarkdownSource, ScrollArea, Text};

#[test]
fn dirty_keeps_four_disjoint_rects() {
    let mut d = DirtyRect::new();
    for i in 0..4 {
        d.mark(Rect::new(i as f32 * 100.0, 0.0, 10.0, 10.0));
    }
    d.mark(Rect::new(5.0, 5.0, 10.0, 10.0)); // overlaps the first: merges
    let rects = d.take_rects();
    assert_eq!(rects.len(), 4);
    assert!(rects.contains(&Rect::new(0.0, 0.0, 15.0, 15.0)));
}

#[test]
fn dirty_merges_a_fifth_rect_where_the_union_grows_least() {
    let mut d = DirtyRect::new();
    for x in [0.0, 300.0, 600.0, 900.0] {
        d.mark(Rect::new(x, 0.0, 10.0, 10.0));
    }
    d.mark(Rect::new(320.0, 0.0, 10.0, 10.0)); // nearest the one at 300
    let rects = d.take_rects();
    assert_eq!(rects.len(), 4);
    assert!(
        rects.contains(&Rect::new(300.0, 0.0, 30.0, 10.0)),
        "{rects:?}"
    );
}

#[test]
fn scroll_rect_moves_rows_inside_the_rect_only() {
    let (w, h) = (4u32, 6u32);
    let mut px = alloc::vec![0u8; (w * h * 4) as usize];
    let mut canvas = FramebufferCanvas::new(&mut px, w * 4, w, h);
    for y in 0..h {
        canvas.fill_rect(
            Rect::new(0.0, y as f32, 4.0, 1.0),
            Color::rgb(y as u8 * 10, 0, 0),
        );
    }
    assert!(canvas.scroll_rect(Rect::new(1.0, 1.0, 2.0, 4.0), 2.0));
    assert!(
        !canvas.scroll_rect(Rect::new(0.5, 0.0, 2.0, 2.0), 1.0),
        "half pixels"
    );
    let red = |x: u32, y: u32| px[((y * w + x) * 4 + 2) as usize];
    // Rows 1–2 of columns 1–2 moved to rows 3–4; rows 1–2 keep theirs; row 5
    // and column 0 are outside the rect.
    assert_eq!([red(1, 3), red(1, 4), red(2, 3)], [10, 20, 10]);
    assert_eq!([red(1, 1), red(1, 2), red(1, 5)], [10, 20, 50]);
    assert_eq!([red(0, 3), red(0, 5)], [30, 50]);
}

fn rows(n: usize, counter: Option<&Signal<String>>) -> FlexBox {
    let mut column = FlexBox::column().hug();
    for i in 0..n {
        column = match (i, counter) {
            (3, Some(text)) => column.child(Text::new(text)),
            _ => column.child(Text::new(format!("Row {i:03} with some text"))),
        };
    }
    column
}

#[test]
fn a_blitted_scroll_draws_what_a_full_repaint_draws() {
    let mut h = Harness::new(ScrollArea::new(rows(200, None)), (300, 200));
    h.frame();
    for dy in [-3.0, -2.0, 1.0, -7.0] {
        h.scroll(100.0, 100.0, 0.0, dy);
        let scrolled = h.frame();
        h.app().mark_dirty();
        assert!(
            h.frame() == scrolled,
            "scroll by {dy} lines differs from a full repaint"
        );
    }
}

#[test]
fn a_signal_after_a_scroll_repaints_where_its_widget_is_now() {
    let text = Signal::new(String::from("Counter 0"));
    let mut h = Harness::new(ScrollArea::new(rows(200, Some(&text))), (300, 200));
    h.frame();
    h.scroll(100.0, 100.0, 0.0, -1.0); // subscriptions of the moved content renewed alone
    h.frame();
    text.set(String::from("Counter 12345"));
    let updated = h.frame();
    h.app().mark_dirty();
    assert!(
        h.frame() == updated,
        "the update went to the widget's old place"
    );
}

/// Counts its layouts.
struct Counted {
    inner: Box<dyn Node>,
    layouts: Rc<Cell<u32>>,
}

impl Node for Counted {
    fn layout(&mut self, c: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.layouts.set(self.layouts.get() + 1);
        self.inner.layout(c, cx)
    }
    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }
    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx)
    }
    fn event(&mut self, e: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(e, cx)
    }
    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.inner.collect_dirty_handles(region)
    }
    fn relayout_inside(&mut self, cx: &mut crate::layout::LayoutCx<'_>) -> bool {
        self.inner.relayout_inside(cx)
    }
    fn child_count(&self) -> usize {
        self.inner.child_count()
    }
    fn child(&self, i: usize) -> Option<&dyn Node> {
        self.inner.child(i)
    }
    fn child_mut(&mut self, i: usize) -> Option<&mut dyn Node> {
        self.inner.child_mut(i)
    }
}

fn counted(node: impl IntoNode, layouts: &Rc<Cell<u32>>) -> Counted {
    Counted {
        inner: node.into_node(),
        layouts: layouts.clone(),
    }
}

#[test]
fn a_growing_message_lays_out_its_scroll_area_only() {
    // Taller than the window from the start: the scroll area keeps its size.
    let source = MarkdownSource::new("A paragraph of an earlier reply.\n\n".repeat(20));
    let root_layouts = Rc::new(Cell::new(0));
    let area = ScrollArea::new(Markdown::from_source(&source));
    let header = Text::new("Header");
    let root = counted(FlexBox::column().child(header).child(area), &root_layouts);
    let mut h = Harness::new(root, (300, 200));
    h.frame();
    let roots = root_layouts.get();
    for i in 0..5 {
        source.append(&format!("\n\nParagraph {i} makes the reply taller."));
        let grown = h.frame();
        h.app().mark_dirty();
        assert!(
            h.frame() == grown,
            "boundary relayout differs from a full one"
        );
    }
    // Each check above forced one full layout; growth itself laid out none.
    assert_eq!(root_layouts.get() - roots, 5, "growth laid out the root");
}

/// Scrolls `root` at `at` a few times; each frame must equal a full repaint.
fn assert_scrolls_like_a_full_repaint(
    root: impl IntoNode,
    size: (u32, u32),
    scale: f32,
    at: (f32, f32),
) {
    let mut h = Harness::with_scale(root, size, scale);
    h.frame();
    for dy in [-3.0, -1.0, 2.0] {
        h.scroll(at.0, at.1, 0.0, dy);
        let scrolled = h.frame();
        h.app().mark_dirty();
        assert!(
            h.frame() == scrolled,
            "scale {scale}, {dy} lines: differs from a full repaint"
        );
    }
}

#[test]
fn a_button_floating_over_a_list_is_not_dragged_by_its_scroll() {
    use crate::widgets::{Align, AlignItems, Button, Stack};
    for scale in [1.0, 2.0] {
        let fab = Align::new(Button::new("New"))
            .horizontal(AlignItems::End)
            .vertical(AlignItems::End);
        let root = Stack::new()
            .child(ScrollArea::new(rows(200, None)))
            .child(fab);
        assert_scrolls_like_a_full_repaint(root, (300, 200), scale, (100.0, 100.0));
    }
}

#[test]
fn a_border_around_a_scroll_area_stays_put() {
    use crate::widgets::Decoration;
    let root = Decoration::new(ScrollArea::new(rows(200, None)))
        .padding(6.0)
        .border_width(2.0)
        .border_color(Color::rgb(200, 0, 0));
    assert_scrolls_like_a_full_repaint(root, (300, 200), 1.0, (100.0, 100.0));
}

#[test]
fn a_scroll_area_running_off_the_window_scrolls_cleanly() {
    use crate::widgets::FlexItem;
    let tall = |h: f32, node: Box<dyn Node>| {
        FlexItem::fixed(FlexBox::column().height(h).child(node)).shrink(0.0)
    };
    let area = tall(150.0, ScrollArea::new(rows(200, None)).into_node());
    let root = FlexBox::column()
        .item(tall(120.0, Text::new("Top").into_node()))
        .item(area);
    assert_scrolls_like_a_full_repaint(root, (300, 200), 1.0, (100.0, 150.0));
}

#[test]
fn moving_focus_to_a_ringless_area_erases_the_old_ring() {
    use crate::event::KeyCode;
    use crate::widgets::{Button, SelectableArea};
    let root = FlexBox::column()
        .child(Button::new("First"))
        .child(SelectableArea::new(Text::new("Plain text")));
    let mut h = Harness::new(root, (300, 120));
    h.frame();
    h.press(KeyCode::Tab);
    h.frame();
    h.press(KeyCode::Tab); // to the area: no ring of its own
    let moved = h.frame();
    h.app().mark_dirty();
    assert!(h.frame() == moved, "the button's ring stayed on screen");
}

#[test]
fn growth_inside_a_disabled_subtree_adds_no_tab_stops() {
    use crate::event::KeyCode;
    use crate::widgets::{Button, Decoration};
    let pressed = Rc::new(Cell::new(0));
    let count = pressed.clone();
    let source = MarkdownSource::new("Reply.\n\n".repeat(30));
    let column = FlexBox::column()
        .child(Button::new("Hidden").on_clicked(move || count.set(count.get() + 1)))
        .child(Markdown::from_source(&source));
    let root = Decoration::new(ScrollArea::new(column)).enabled(false);
    let mut h = Harness::new(root, (300, 200));
    h.frame();
    source.append("\n\nMore text that grows the reply.");
    h.frame();
    h.press(KeyCode::Tab);
    h.press(KeyCode::Enter);
    h.frame();
    assert_eq!(pressed.get(), 0, "a disabled button took the focus");
}
