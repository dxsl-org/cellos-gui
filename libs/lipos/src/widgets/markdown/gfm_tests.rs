// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown rendering of GFM blocks, the app's hooks and streaming.

extern crate alloc;
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use super::block_layout::Body;
use super::{CodeStyle, Markdown, MarkdownSource};
use crate::canvas::{Bitmap, Color};
use crate::dirty::DirtyRect;
use crate::event::{Event, MouseButton};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Size};
use crate::node::{send, Node};
use crate::signal::Signal;
use crate::testing::Harness;
use crate::text::FontId;
use crate::theme::{Theme, LIGHT_THEME};
use crate::widgets::style::test_support::{paint_node, text_color};
use crate::widgets::ScrollArea;

fn lay(view: &mut Markdown, w: f32) -> Size {
    view.layout(
        Constraints::new(Point::ZERO, Size::new(w, 100_000.0)),
        &mut crate::layout::LayoutCx::new(&mut FontContext::default()),
    )
}

/// A reply with every block kind, about `n` KB long.
fn transcript(n: usize) -> String {
    let unit = "## Step\n\nSome **bold**, `code` and [a link](https://x.org) ~~gone~~.\n\n\
        1. first\n2. second\n   - nested\n\n- [x] done\n- [ ] open\n\n> quoted *text*\n\n\
        | a | b |\n|:--|--:|\n| 1 | two |\n\n```rust\nfn main() {\n    let x = 1;\n}\n```\n\n";
    unit.repeat(n * 1024 / unit.len() + 1)
}

#[test]
fn streamed_render_equals_one_shot() {
    let text = transcript(20);
    let one_shot = {
        let mut h = Harness::new(ScrollArea::new(Markdown::new(text.clone())), (480, 640));
        h.frame()
    };
    let source = MarkdownSource::default();
    let mut h = Harness::new(ScrollArea::new(Markdown::from_source(&source)), (480, 640));
    let mut at = 0;
    while at < text.len() {
        let mut end = (at + 97).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        source.append(&text[at..end]);
        h.frame();
        at = end;
    }
    assert!(
        h.frame() == one_shot,
        "the streamed frame differs from one parse"
    );
}

#[test]
fn append_relayouts_only_the_open_block() {
    let source = MarkdownSource::default();
    source.append(&transcript(4));
    let mut view = Markdown::from_source(&source);
    let layouts = view.block_layout_counter();
    lay(&mut view, 600.0);
    let _handles = view.collect_dirty_handles(Rc::new(RefCell::new(DirtyRect::new())));
    source.append("Streaming a para");
    lay(&mut view, 600.0);
    let before = layouts();
    for word in [" graph", " that", " grows"] {
        source.append(word);
        lay(&mut view, 600.0);
    }
    assert_eq!(layouts() - before, 3, "one block per append");
}

#[test]
fn the_highlighter_runs_only_for_the_open_code_block() {
    let source = MarkdownSource::default();
    source.append("```rust\nfn a() {}\n```\n\n```rust\nlet b");
    let calls = Rc::new(Cell::new(0));
    let seen = calls.clone();
    let mut view = Markdown::from_source(&source).highlighter(move |_, code| {
        seen.set(seen.get() + 1);
        alloc::vec![(
            0..code.len().min(3),
            CodeStyle {
                bold: true,
                ..CodeStyle::default()
            }
        )]
    });
    let run = view.highlight_counter();
    lay(&mut view, 600.0);
    assert_eq!(run(), 2);
    for more in [" = 1;", "\nlet c", " = 2;"] {
        source.append(more);
        lay(&mut view, 600.0);
    }
    assert_eq!(
        (run(), calls.get()),
        (5, 5),
        "the closed block stays cached"
    );
    // A new width lays every block out again but highlights none again.
    lay(&mut view, 500.0);
    assert_eq!(calls.get(), 5);
}

#[test]
fn highlighted_code_is_monospace_and_coloured() {
    let red = Color::rgb(200, 0, 0);
    let mut view = Markdown::new("```\nlet x\n```").highlighter(move |_, _| {
        alloc::vec![
            (
                0..3,
                CodeStyle {
                    color: Some(red),
                    ..CodeStyle::default()
                }
            ),
            (2..9, CodeStyle::default())
        ]
    });
    let buf = paint_node(&mut view, &LIGHT_THEME);
    assert_eq!(text_color(&buf, "let"), Some(red));
    assert_eq!(text_color(&buf, " x"), Some(LIGHT_THEME.text_primary()));
    let doc = view.doc.borrow();
    let Body::Code { para, .. } = &doc.laid[0].body else {
        panic!("a code block");
    };
    assert!(para
        .runs
        .iter()
        .all(|r| r.run.glyphs.iter().all(|g| g.font == FontId::MONO)));
}

#[test]
fn a_wide_table_scrolls_sideways() {
    let row = format!("|{}", " a long header cell |".repeat(12));
    let md = format!("{row}\n|{}\n{row}\n", "---|".repeat(12));
    let mut view = Markdown::new(md);
    lay(&mut view, 300.0);
    let max = view.doc.borrow().laid[0].max_scroll();
    assert!(max > 300.0, "{max}");
    let scroll = |view: &mut Markdown, dx| {
        send(
            view,
            &Event::Scroll {
                pos: Point::new(10.0, 10.0),
                delta_x: dx,
                delta_y: 0.0,
                unit: crate::event::ScrollUnit::Lines,
            },
        )
    };
    assert!(!scroll(&mut view, 1.0), "already at the left edge");
    assert!(scroll(&mut view, -2.0));
    assert_eq!(view.doc.borrow().laid[0].scroll_x, 80.0);
    for _ in 0..1_000 {
        scroll(&mut view, -1.0);
    }
    assert_eq!(view.doc.borrow().laid[0].scroll_x, max);
}

#[test]
fn an_image_shows_its_alt_then_its_bitmap_relaying_out_one_block() {
    let bitmap: Signal<Option<Bitmap>> = Signal::new(None);
    let loaded = bitmap.clone();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = asked.clone();
    let md = "Before\n\n![a cat](cat.png)\n\nAfter";
    let mut view = Markdown::new(md).image_resolver(move |src| {
        log.borrow_mut().push(String::from(src));
        (&loaded).into()
    });
    let layouts = view.block_layout_counter();
    let tall_before = lay(&mut view, 400.0).h;
    let dirty = Rc::new(RefCell::new(DirtyRect::new()));
    let _handles = view.collect_dirty_handles(dirty.clone());
    let before = layouts();
    bitmap.set(Bitmap::from_bgra(200, 150, alloc::vec![0; 200 * 150 * 4]));
    assert!(dirty.borrow_mut().take_layout_dirty());
    let tall_after = lay(&mut view, 400.0).h;
    assert_eq!(layouts() - before, 1);
    assert!(
        tall_after > tall_before + 100.0,
        "{tall_before} -> {tall_after}"
    );
    assert_eq!(*asked.borrow(), ["cat.png"]);
}

#[test]
fn the_copy_button_hands_over_the_code() {
    let copied = Rc::new(RefCell::new(String::new()));
    let sink = copied.clone();
    let mut view = Markdown::new("```\nlet x = 1;\n```")
        .on_code_copy(move |code| *sink.borrow_mut() = String::from(code));
    lay(&mut view, 400.0);
    let doc_px = view.doc.borrow().px;
    let button = super::paint::copy_button(crate::layout::Rect::new(0.0, 0.0, 400.0, 40.0), doc_px);
    let pos = Point::new(button.x + 2.0, button.y + 2.0);
    assert!(send(
        &mut view,
        &Event::MousePress {
            pos,
            button: MouseButton::Left
        }
    ));
    assert_eq!(*copied.borrow(), "let x = 1;\n");
}

#[test]
fn a_scroll_area_hands_sideways_scroll_to_a_wide_block() {
    let code = format!("```\n{}\n```", "wide ".repeat(200));
    let mut h = Harness::new(ScrollArea::new(Markdown::new(code)), (300, 200));
    let before = h.frame();
    h.scroll(100.0, 30.0, -3.0, 0.0);
    assert!(h.frame() != before, "the code block did not scroll");
}

#[test]
fn a_streamed_code_block_keeps_its_sideways_scroll() {
    let source = MarkdownSource::default();
    source.append(&format!("```\n{}\n", "wide ".repeat(200)));
    let mut view = Markdown::from_source(&source);
    lay(&mut view, 300.0);
    let at = Point::new(10.0, 10.0);
    send(
        &mut view,
        &Event::Scroll {
            pos: at,
            delta_x: -2.0,
            delta_y: 0.0,
            unit: crate::event::ScrollUnit::Lines,
        },
    );
    source.append("more");
    lay(&mut view, 300.0);
    assert_eq!(view.doc.borrow().laid[0].scroll_x, 80.0);
}

#[test]
fn a_long_list_number_stays_inside_the_widget() {
    let mut view = Markdown::new("998. a\n999. b\n1000. c");
    lay(&mut view, 300.0);
    let fonts = crate::font_context::FontContext::default();
    let px = view.doc.borrow().px;
    let label = super::block_layout::measure("1000.", px, fonts.fonts());
    let doc = view.doc.borrow();
    let Body::Text { x, .. } = &doc.laid[0].body else {
        panic!("a list item");
    };
    assert!(
        *x >= label + super::block_layout::MARKER_GAP,
        "{x} < {label}"
    );
}
