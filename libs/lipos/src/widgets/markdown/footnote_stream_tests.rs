// SPDX-License-Identifier: MIT OR Apache-2.0
//! Footnotes while a document streams or is edited: frames equal one parse,
//! and an update flattens and lays out only what it changed.

extern crate alloc;
use alloc::{format, rc::Rc, string::String};
use core::cell::RefCell;

use super::flatten::Piece;
use super::footnote_tests::{stream, NOTES};
use super::footnote_view_tests::lay;
use super::{Markdown, MarkdownSource};
use crate::dirty::DirtyRect;
use crate::node::Node;
use crate::testing::Harness;
use crate::widgets::ScrollArea;

#[test]
fn a_streamed_document_renders_as_one_parse() {
    let one_shot = Harness::new(ScrollArea::new(Markdown::new(NOTES)), (480, 640)).frame();
    for n in [1, 5, 23] {
        let source = MarkdownSource::default();
        let mut h = Harness::new(ScrollArea::new(Markdown::from_source(&source)), (480, 640));
        stream(NOTES, n, |chunk| {
            source.append(chunk);
            h.frame();
        });
        assert!(h.frame() == one_shot, "chunks of {n}: the frame differs");
    }
    // An edit renumbering everything renders as one parse of the new text.
    let source = MarkdownSource::new(NOTES);
    let mut h = Harness::new(ScrollArea::new(Markdown::from_source(&source)), (480, 640));
    h.frame();
    for edited in [
        NOTES.replacen("safe[^safe]", "safe", 1),
        NOTES.replacen("[^list]: Listed.\n", "", 1),
        NOTES.replacen("Rust", "Rust[^unused]", 1),
    ] {
        source.set(&edited);
        let fresh = Harness::new(ScrollArea::new(Markdown::new(edited)), (480, 640)).frame();
        assert!(h.frame() == fresh, "the edited frame differs");
    }
}

#[test]
fn random_edits_render_as_one_parse() {
    const INSERTS: [&str; 8] = [
        "[^safe]",
        "[^list]",
        "[^new]",
        "\n[^new]: note\n",
        "\n\n[^safe]: again\n",
        "    ",
        "\n\n",
        "- ",
    ];
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut text = format!("{NOTES}\n{NOTES}");
    let source = MarkdownSource::new(text.as_str());
    let mut view = view_of(&source);
    for step in 0..300 {
        let mut at = below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        if below(2) == 0 {
            text.insert_str(at, INSERTS[below(INSERTS.len())]);
        } else {
            let mut end = (at + below(20)).min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.replace_range(at..end.max(at), "");
        }
        source.set(&text);
        lay(&mut view);
        let fresh = view_of(&MarkdownSource::new(text.as_str()));
        let (a, b) = (view.doc.borrow(), fresh.doc.borrow());
        assert!(a.pieces == b.pieces, "step {step}: {text:?}");
        let ys = |d: &super::doc::Doc| {
            d.laid
                .iter()
                .map(|l| (l.y, l.size))
                .collect::<alloc::vec::Vec<_>>()
        };
        assert!(ys(&a) == ys(&b), "step {step}: layout differs");
        assert_eq!(a.starts, b.starts, "step {step}");
    }
}

/// A view of `source` laid out once, in a tree (so edits are incremental).
fn view_of(source: &MarkdownSource) -> Markdown {
    let mut view = Markdown::from_source(source);
    lay(&mut view);
    let _ = view.collect_dirty_handles(Rc::new(RefCell::new(DirtyRect::new())));
    view
}

#[test]
fn citing_paragraphs_streamed_after_notes_leave_the_notes_alone() {
    let mut text = String::from("[^a]: First note.\n[^b]: Second note.\n\n");
    for i in 0..40 {
        text += &format!("Paragraph {i} cites[^a] and[^b].\n\n");
    }
    let source = MarkdownSource::new(text);
    let mut view = view_of(&source);
    let (notes, layouts) = (
        view.doc.borrow().footnotes.notes_flattened,
        view.block_layouts(),
    );
    for i in 0..20 {
        stream(&format!("More {i}, citing[^b] then[^a].\n\n"), 7, |chunk| {
            source.append(chunk);
            lay(&mut view);
        });
    }
    let doc = view.doc.borrow();
    assert_eq!(
        doc.footnotes.notes_flattened, notes,
        "no note flattened again"
    );
    // One block per append: the open paragraph.
    let appends = 20 * "More 10, citing[^b] then[^a].\n\n".len().div_ceil(7);
    assert!(view.block_layouts() - layouts <= appends as u32 + 20);
    drop(doc);
    let fresh = view_of(&MarkdownSource::new(String::from(&*source.text())));
    assert_eq!(view.doc.borrow().pieces, fresh.doc.borrow().pieces);
}

#[test]
fn a_definition_arriving_lays_out_only_the_citing_block_and_its_note() {
    let mut text = String::from("Cites[^x].\n\n");
    for i in 0..30 {
        text += &format!("Plain paragraph {i}.\n\n");
    }
    let source = MarkdownSource::new(text);
    let mut view = view_of(&source);
    let layouts = view.block_layouts();
    source.append("[^x]: The note.");
    lay(&mut view);
    // The citing block, then the divider and the note.
    assert_eq!(view.block_layouts() - layouts, 3);
    let doc = view.doc.borrow();
    assert!(
        matches!(&doc.pieces[0], Piece::Paragraph { spans } if spans.iter().any(|s| s.superscript))
    );
}

#[test]
fn a_label_cited_everywhere_gaining_and_losing_its_definition_relays_only_its_citers() {
    let citers = 2000;
    let text: String = (0..citers)
        .map(|i| format!("Paragraph {i}[^a].\n\n"))
        .collect();
    let source = MarkdownSource::new(text.as_str());
    let mut view = view_of(&source);
    let layouts = view.block_layouts();
    source.append("[^a]: The note.");
    lay(&mut view);
    // Every citing paragraph, the divider and the note.
    assert_eq!(view.block_layouts() - layouts, citers + 2);
    let fresh = view_of(&MarkdownSource::new(String::from(&*source.text())));
    assert!(view.doc.borrow().pieces == fresh.doc.borrow().pieces);
    let layouts = view.block_layouts();
    source.set(&text);
    lay(&mut view);
    assert_eq!(view.block_layouts() - layouts, citers);
    let fresh = view_of(&MarkdownSource::new(text.as_str()));
    assert!(view.doc.borrow().pieces == fresh.doc.borrow().pieces);
}

/// Renders the footnotes sample and checks the section is drawn below the
/// text; with `LIPOS_SAVE_PNG` set (and `std`, `image-decode`) it also
/// writes it to `target/tmp/footnotes.png` for review.
#[test]
fn the_section_is_drawn_after_the_document() {
    let view = Markdown::new(NOTES);
    let doc = view.doc.clone();
    let mut h = Harness::new(view, (520, 420));
    let frame = h.frame();
    #[cfg(all(feature = "std", feature = "image-decode"))]
    {
        extern crate std;
        if std::env::var_os("LIPOS_SAVE_PNG").is_some() {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/tmp");
            std::fs::create_dir_all(dir).expect("target/tmp");
            h.save_png(format!("{dir}/footnotes.png")).expect("png");
        }
    }
    // The divider: the first row of one colour, not the background's, across
    // the text, between the last block and the first note.
    let (w, h_px) = (520usize, 420usize);
    let px = |x: usize, y: usize| &frame[(y * w + x) * 4..][..4];
    let background = px(w - 1, h_px - 1);
    let row_is_divider = |y: usize| {
        let first = px(40, y);
        first != background && (40..400).all(|x| px(x, y) == first)
    };
    let divider = (0..h_px).find(|&y| row_is_divider(y)).expect("a divider");
    let doc = doc.borrow();
    let at = doc
        .pieces
        .iter()
        .position(|p| matches!(p, Piece::Footnotes));
    let at = at.expect("a section");
    let (above, below) = (&doc.laid[at - 1], &doc.laid[at + 1]);
    let (text_end, notes_top) = (above.y + above.size.h, below.y);
    assert!(
        (text_end..notes_top).contains(&(divider as f32)),
        "divider at {divider}, the text ends at {text_end}, the notes start at {notes_top}"
    );
}
