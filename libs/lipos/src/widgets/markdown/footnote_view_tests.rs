// SPDX-License-Identifier: MIT OR Apache-2.0
//! Footnotes in the widget: numbered references, the section at the end,
//! links, copy, accessibility and the limit.

extern crate alloc;
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::flatten::{Marker, Piece};
use super::footnote_tests::NOTES;
use super::parse::MAX_FOOTNOTES;
use super::Markdown;
use crate::font_context::FontContext;
use crate::layout::{Constraints, LayoutCx, Point, Size};
use crate::node::Node;
use crate::testing::Harness;
use crate::widgets::text::plain_text;
use crate::widgets::SelectableText;

/// Lays `view` out at 600 px wide.
pub(super) fn lay(view: &mut Markdown) -> Size {
    let mut font = FontContext::default();
    view.layout(
        Constraints::new(Point::ZERO, Size::new(600.0, 100_000.0)),
        &mut LayoutCx::new(&mut font),
    )
}

/// The pieces of the footnote section: number marker and text of each.
fn section(view: &Markdown) -> Vec<(Marker, String)> {
    let doc = view.doc.borrow();
    let at = doc
        .pieces
        .iter()
        .position(|p| matches!(p, Piece::Footnotes));
    doc.pieces[at.expect("a footnote section") + 1..]
        .iter()
        .map(|p| match p {
            Piece::ListItem { marker, spans, .. } => (*marker, plain_text(spans)),
            Piece::Code { text, .. } => (Marker::None, format!("code {text}")),
            other => panic!("not a note: {other:?}"),
        })
        .collect()
}

#[test]
fn notes_are_numbered_by_first_reference_and_listed_at_the_end() {
    let mut view = Markdown::new(NOTES);
    lay(&mut view);
    let note = |marker, text: &str| (marker, String::from(text));
    assert_eq!(
        section(&view),
        [
            note(
                Marker::Number(1),
                "Without a garbage collector. The borrow checker proves it."
            ),
            note(Marker::None, "A second paragraph, with a link. ↩"),
            note(Marker::Number(2), "Zero-cost abstractions. ↩"),
            note(Marker::Number(3), "Listed. ↩"),
        ]
    );
    let doc = view.doc.borrow();
    let Piece::Paragraph { spans } = &doc.pieces[0] else {
        panic!("a paragraph first");
    };
    let refs: Vec<(&str, Option<&str>)> = spans
        .iter()
        .filter(|s| s.link.is_some())
        .map(|s| (s.text.as_str(), s.link.as_deref()))
        .collect();
    assert_eq!(refs, [("1", Some("#fn-1")), ("2", Some("#fn-2"))]);
    let shown = |p: &Piece| match p {
        Piece::Paragraph { spans } => plain_text(spans),
        _ => String::new(),
    };
    assert!(
        !doc.pieces.iter().any(|p| shown(p).contains("Never cited")),
        "an unreferenced note is not shown"
    );
}

#[test]
fn a_note_not_starting_with_a_paragraph_keeps_its_number() {
    let mut view = Markdown::new(
        "Code[^c] and a list[^l].\n\n[^c]:\n    ```\n    let x;\n    ```\n[^l]:\n    - item\n",
    );
    lay(&mut view);
    let note = |marker, text: &str| (marker, String::from(text));
    assert_eq!(
        section(&view),
        [
            note(Marker::Number(1), ""),
            note(Marker::None, "code let x;\n"),
            note(Marker::None, "↩"),
            note(Marker::Number(2), ""),
            note(Marker::Bullet, "item ↩"),
        ]
    );
}

#[test]
fn clicking_a_reference_reports_its_note() {
    let clicked = Rc::new(RefCell::new(Vec::<String>::new()));
    let seen = clicked.clone();
    let view = Markdown::new("Cited[^a].\n\n[^a]: The note.")
        .on_link(move |url| seen.borrow_mut().push(String::from(url)));
    let doc = view.doc.clone();
    let mut h = Harness::new(view, (400, 300));
    h.frame();
    let link_at = |piece: usize, url: &str| {
        let doc = doc.borrow();
        let laid = &doc.laid[piece];
        let super::block_layout::Body::Text { x, para } = &laid.body else {
            panic!("text");
        };
        let (Piece::Paragraph { spans } | Piece::ListItem { spans, .. }) = &doc.pieces[piece]
        else {
            panic!("text");
        };
        let span = spans.iter().position(|s| s.link.as_deref() == Some(url));
        let run = para.runs.iter().find(|r| Some(r.span as usize) == span);
        let run = run.expect("a run");
        let line = &para.lines[run.line as usize];
        (
            x + run.x + run.run.width / 2.0,
            laid.y + line.y + line.height / 2.0,
        )
    };
    let (reference, back) = (link_at(0, "#fn-1"), link_at(2, "#fnref-1"));
    h.click(reference.0, reference.1);
    h.click(back.0, back.1);
    assert_eq!(*clicked.borrow(), ["#fn-1", "#fnref-1"]);
}

const CITED: &str = "Cited[^a] here.\n\n[^a]: The *note*.\n\nAfter.";

#[test]
fn copy_and_screen_readers_keep_the_reference_apart() {
    let mut view = Markdown::new(CITED);
    lay(&mut view);
    let text = view.text_in(0..view.text_len());
    assert_eq!(text, "Cited\u{a0}1 here.\nAfter.\nThe note. ↩");
    let mut node = crate::access::AccessNode::default();
    view.accessibility(&mut node);
    let parts: Vec<(Option<crate::access::AccessRole>, &str)> = node
        .parts
        .iter()
        .map(|p| (p.role, p.label.as_str()))
        .collect();
    use crate::access::AccessRole::{ListItem, Paragraph, Separator};
    assert_eq!(
        parts,
        [
            (Some(Paragraph), "Cited footnote 1 here."),
            (Some(Paragraph), "After."),
            (Some(Separator), "Footnotes"),
            (Some(ListItem), "The note. Back to reference 1"),
        ]
    );
}

#[test]
fn copying_a_note_as_markdown_gives_its_definition() {
    let mut view = Markdown::new(CITED);
    lay(&mut view);
    let text = view.text_in(0..view.text_len());
    let note = text.find("The note").expect("the note");
    let source = |range| view.source_in(range).expect("a source");
    assert_eq!(source(note..note + 4), "[^a]: The *note*.");
    let after = text.find("After").expect("the last block");
    assert_eq!(
        source(after..note + 4),
        CITED["Cited[^a] here.\n\n".len()..]
    );
    assert_eq!(source(0..text.len()), CITED);
}

#[test]
fn past_the_limit_references_show_as_written() {
    let refs: String = (0..=MAX_FOOTNOTES).map(|i| format!("[^{i}]")).collect();
    let defs: String = (0..=MAX_FOOTNOTES)
        .map(|i| format!("[^{i}]: n\n"))
        .collect();
    let mut view = Markdown::new(format!("{refs}\n\n{defs}"));
    lay(&mut view);
    let notes = section(&view);
    assert_eq!(
        notes.iter().filter(|(m, _)| *m != Marker::None).count(),
        MAX_FOOTNOTES
    );
    let doc = view.doc.borrow();
    let Piece::Paragraph { spans } = &doc.pieces[0] else {
        panic!("a paragraph first");
    };
    let last = spans.last().expect("spans");
    assert_eq!(
        (last.text.as_str(), last.superscript),
        (format!("[^{MAX_FOOTNOTES}]").as_str(), false)
    );
}
