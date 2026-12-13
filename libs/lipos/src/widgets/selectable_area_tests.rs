// SPDX-License-Identifier: MIT OR Apache-2.0
//! `SelectableArea`: drag, click counts, keys and copy across read-only text.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::{CopiedText, FlexBox, Markdown, RichText, SelectableArea, TextSpan};
use crate::event::{KeyCode, Modifiers};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::platform::Platform;
use crate::testing::Harness;
use crate::text::FontId;

/// A clipboard the test can read.
#[derive(Clone, Default)]
struct Clipboard(Rc<RefCell<Option<String>>>);

impl Platform for Clipboard {
    fn clipboard_text(&self) -> Option<String> {
        self.0.borrow().clone()
    }
    fn set_clipboard_text(&self, text: &str) {
        *self.0.borrow_mut() = Some(String::from(text));
    }
    fn set_text_input(&self, _area: Option<Rect>) {}
}

const CTRL: Modifiers = Modifiers {
    shift: false,
    ctrl: true,
    alt: false,
    logo: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
    logo: false,
};

/// Pen x after `text` in the body font.
fn x_after(text: &str) -> f32 {
    let font = FontContext::default();
    font.fonts().shape(text, FontId::UI, font.size_px()).width
}

/// Height of `md` laid out alone at `w`.
fn height(md: &str, w: f32) -> f32 {
    Markdown::new(String::from(md))
        .layout(
            Constraints::new(Point::ZERO, Size::new(w, 1_000.0)),
            &mut crate::layout::LayoutCx::new(&mut FontContext::default()),
        )
        .h
}

fn harness(root: impl crate::node::IntoNode) -> (Harness, Clipboard) {
    let mut h = Harness::new(root, (400, 300));
    let clip = Clipboard::default();
    h.app().set_platform(Box::new(clip.clone()));
    h.frame();
    (h, clip)
}

fn copied(h: &mut Harness, clip: &Clipboard) -> Option<String> {
    h.press_with(KeyCode::Char('c'), CTRL);
    clip.0.borrow().clone()
}

const A: &str = "Alpha beta gamma";
const B: &str = "Delta epsilon";

fn two_documents() -> FlexBox {
    FlexBox::column()
        .child(Markdown::new(String::from(A)))
        .child(Markdown::new(String::from(B)))
}

#[test]
fn drag_across_two_markdown_children_copies_exact_text() {
    let (mut h, clip) = harness(SelectableArea::new(two_documents()));
    let b_top = height(A, 400.0);
    let from = (x_after("Alpha b") + 0.4, 8.0);
    let to = (x_after("Delta e") + 0.4, b_top + 8.0);
    h.drag(from, to, 4);
    assert_eq!(copied(&mut h, &clip).as_deref(), Some("eta gamma\nDelta e"));
}

#[test]
fn double_click_selects_a_uax29_word() {
    let text = "xin chào 日本";
    let spans = alloc::vec![TextSpan::plain(text)];
    let (mut h, clip) = harness(SelectableArea::new(RichText::new(spans)));
    h.double_click(x_after("xin ch") + 0.4, 8.0);
    assert_eq!(copied(&mut h, &clip).as_deref(), Some("chào"));
    h.press_with(KeyCode::Escape, Modifiers::default());
    // Ideographs are one word each: UAX #29 has no dictionary.
    h.advance(1_000);
    h.double_click(x_after("xin chào ") + 2.0, 8.0);
    assert_eq!(copied(&mut h, &clip).as_deref(), Some("日"));
}

#[test]
fn triple_click_selects_a_block() {
    let md = "First paragraph here.\n\nSecond one.";
    let (mut h, clip) = harness(SelectableArea::new(Markdown::new(String::from(md))));
    h.triple_click(x_after("First pa"), 8.0);
    assert_eq!(
        copied(&mut h, &clip).as_deref(),
        Some("First paragraph here.")
    );
}

#[test]
fn shift_arrows_extend_and_escape_clears() {
    let (mut h, clip) = harness(SelectableArea::new(two_documents()));
    h.click(x_after("Alpha ") + 0.4, 8.0);
    for _ in 0..4 {
        h.press_with(KeyCode::Right, SHIFT);
    }
    assert_eq!(copied(&mut h, &clip).as_deref(), Some("beta"));
    h.press_with(KeyCode::End, SHIFT);
    h.press_with(KeyCode::Right, SHIFT); // into the second document
    h.press_with(KeyCode::Right, SHIFT);
    assert_eq!(copied(&mut h, &clip).as_deref(), Some("beta gamma\nD"));
    h.press_with(KeyCode::Escape, Modifiers::default());
    *clip.0.borrow_mut() = None;
    assert_eq!(
        copied(&mut h, &clip),
        None,
        "nothing selected, nothing copied"
    );
}

#[test]
fn ctrl_a_selects_everything_in_the_focused_area() {
    let (mut h, clip) = harness(SelectableArea::new(two_documents()));
    h.click(5.0, 8.0);
    h.press_with(KeyCode::Char('a'), CTRL);
    assert_eq!(
        copied(&mut h, &clip).as_deref(),
        Some("Alpha beta gamma\nDelta epsilon")
    );
}

#[test]
fn the_copy_hook_chooses_the_text() {
    let seen = Rc::new(RefCell::new(Vec::<CopiedText>::new()));
    let log = seen.clone();
    let area =
        SelectableArea::new(Markdown::new(String::from("Some **bold** text"))).on_copy(move |c| {
            log.borrow_mut().push(c.clone());
            c.source.clone()
        });
    let (mut h, clip) = harness(area);
    h.click(5.0, 8.0);
    h.press_with(KeyCode::Char('a'), CTRL);
    assert_eq!(copied(&mut h, &clip).as_deref(), Some("Some **bold** text"));
    assert_eq!(seen.borrow()[0].text, "Some bold text");
}

#[test]
fn a_press_on_a_link_follows_it_and_selects_nothing() {
    let followed = Rc::new(RefCell::new(String::new()));
    let sink = followed.clone();
    let md = Markdown::new(String::from("[link](https://x.org) after"))
        .on_link(move |u| *sink.borrow_mut() = String::from(u));
    let (mut h, clip) = harness(SelectableArea::new(md));
    h.drag((5.0, 8.0), (5.0, 8.0), 1);
    assert_eq!(*followed.borrow(), "https://x.org");
    assert_eq!(copied(&mut h, &clip), None);
}
