// SPDX-License-Identifier: MIT OR Apache-2.0
//! Footnotes in the parser: references, definitions, labels, nesting and
//! incremental equality.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};

use super::parse::{parse, Block, BlockKind, IncrementalDoc, MAX_FOOTNOTES, MAX_NESTING};
use crate::widgets::text::TextSpan;

/// A reply citing its sources, the definitions in the middle and the end.
pub(super) const NOTES: &str = "Rust is memory safe[^safe] and fast[^Speed Note].\n\n\
    [^safe]: Without a garbage collector.\n\
    \x20   The borrow checker *proves* it.\n\
    \n\
    \x20   A second paragraph, with a [link](https://x.org).\n\n\
    It also has [^undefined] text and cites safety again[^SAFE].\n\n\
    - a list citing[^list]\n\n\
    [^speed   note]: Zero-cost abstractions.\n\
    [^list]: Listed.\n\
    [^unused]: Never cited.\n\
    [^safe]: A duplicate, ignored.\n";

fn para(block: &Block) -> &[TextSpan] {
    match &block.kind {
        BlockKind::Paragraph(spans) => spans,
        other => panic!("not a paragraph: {other:?}"),
    }
}

fn label(block: &Block) -> &str {
    match &block.kind {
        BlockKind::FootnoteDefinition { label } => label,
        other => panic!("not a definition: {other:?}"),
    }
}

/// The text of `spans`, references as `^label`.
fn text(spans: &[TextSpan]) -> String {
    spans
        .iter()
        .map(|s| match (&s.link, s.superscript) {
            (Some(link), true) => format!("^{}", link.trim_start_matches("#fn-")),
            _ => s.text.clone(),
        })
        .collect()
}

#[test]
fn references_resolve_only_to_defined_labels() {
    let blocks = parse(NOTES);
    let first = para(&blocks[0]);
    assert_eq!(text(first), "Rust is memory safe^safe and fast^speed note.");
    let refs: Vec<&TextSpan> = first.iter().filter(|s| s.superscript).collect();
    assert_eq!(refs[1].text, "Speed Note", "the label as written");
    assert_eq!(
        text(para(&blocks[2])),
        "It also has [^undefined] text and cites safety again^safe."
    );
    let labels: Vec<&str> = blocks[4..].iter().map(label).collect();
    assert_eq!(labels, ["speed note", "list", "unused", "safe"]);
}

#[test]
fn a_definition_holds_its_indented_blocks() {
    let blocks = parse(NOTES);
    assert_eq!(label(&blocks[1]), "safe");
    let body = &blocks[1].children;
    assert_eq!(body.len(), 2, "{body:?}");
    assert_eq!(
        text(para(&body[0])),
        "Without a garbage collector. The borrow checker proves it."
    );
    assert!(para(&body[0])
        .iter()
        .any(|s| s.italic && s.text == "proves"));
    assert_eq!(text(para(&body[1])), "A second paragraph, with a link.");
    // The definition ends at the first line not indented.
    assert!(matches!(blocks[2].kind, BlockKind::Paragraph(_)));
    let code = parse("[^a]: one\n\n        code\nafter[^a]");
    assert!(matches!(code[0].children[1].kind, BlockKind::Code { .. }));
    assert_eq!(text(para(&code[1])), "after^a");
}

#[test]
fn a_definition_interrupts_a_paragraph_and_ends_the_previous_one() {
    let blocks = parse("text[^a]\n[^a]: one\n[^b]: two\nlazy\n");
    assert_eq!(blocks.len(), 3);
    assert_eq!(text(para(&blocks[0])), "text^a");
    assert_eq!(text(para(&blocks[2].children[0])), "two lazy");
}

#[test]
fn links_win_over_references_and_bad_labels_stay_text() {
    let blocks = parse("[^a](https://x.org) ![^a] [^ ] [^a [b]] `[^a]`\n\n[^a]: note");
    let spans = para(&blocks[0]);
    assert_eq!(spans[0].link.as_deref(), Some("https://x.org"));
    assert_eq!(spans[0].text, "^a");
    assert_eq!(text(spans), "^a !^a [^ ] [^a [b]] [^a]");
    assert!(spans.last().is_some_and(|s| s.code), "code stays code");
    let long = format!("[^{}]\n\n[^{0}]: x", "a".repeat(1000));
    assert!(parse(&long)
        .iter()
        .all(|b| !matches!(b.kind, BlockKind::FootnoteDefinition { .. })));
}

#[test]
fn definitions_nest_at_most_max_nesting_deep() {
    for quotes in [MAX_NESTING - 1, MAX_NESTING] {
        let deep = format!("{}[^a]: x", "> ".repeat(quotes));
        let mut block = &parse(&deep)[0];
        let mut containers = 0;
        while let Some(child) = block.children.first() {
            (block, containers) = (child, containers + 1);
        }
        assert_eq!(containers, MAX_NESTING);
        let expected = if quotes < MAX_NESTING { "x" } else { "[^a]: x" };
        assert_eq!(text(para(block)), expected);
    }
}

/// `text` appended in chunks of `n` bytes (rounded to char boundaries).
pub(super) fn stream(text: &str, n: usize, mut each: impl FnMut(&str)) {
    let mut at = 0;
    while at < text.len() {
        let mut end = (at + n).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        each(&text[at..end]);
        at = end;
    }
}

#[test]
fn streamed_definitions_resolve_earlier_references() {
    for n in [1, 3, 7, 40] {
        let mut doc = IncrementalDoc::default();
        stream(NOTES, n, |chunk| {
            doc.append(chunk);
            doc.update();
            assert_eq!(doc.blocks(), parse(doc.source()), "{n}: {:?}", doc.source());
        });
    }
    // The definition arriving rebuilds the first block, and says so, not
    // the block between.
    let mut doc = IncrementalDoc::new("See[^n].\n\nMore.\n\n");
    doc.update();
    doc.append("[^n]: note");
    doc.update();
    assert_eq!(
        (doc.changed(), doc.replaced(), doc.refreshed()),
        (2..3, 0, &[0][..])
    );
    assert_eq!(text(para(&doc.blocks()[0])), "See^n.");
    // Removing it turns the reference back into text.
    doc.set("See[^n].\n\nMore.\n\n[^m]: note");
    doc.update();
    assert_eq!(doc.blocks(), parse(doc.source()));
    assert_eq!(doc.refreshed(), [0]);
    assert_eq!(text(para(&doc.blocks()[0])), "See[^n].");
}

#[test]
fn definitions_streamed_one_by_one_rebuild_only_the_citing_block_once_each() {
    let labels = 60;
    let cites: String = (0..labels).map(|i| format!("[^{i}]")).collect();
    let mut doc = IncrementalDoc::new(format!("{cites}\n\nBetween.\n\n"));
    doc.update();
    for i in 0..labels {
        doc.append(&format!("[^{i}]: note {i}\n"));
        doc.update();
        assert_eq!(doc.refreshed(), [0], "definition {i}");
        assert!(
            doc.changed().start >= 2,
            "definition {i}: not the blocks before"
        );
    }
    assert_eq!(doc.refreshes(), labels);
    assert_eq!(doc.blocks(), parse(doc.source()));
    assert!(para(&doc.blocks()[0]).iter().all(|s| s.superscript));
}

#[test]
fn only_the_first_max_footnotes_labels_defined_count() {
    let defs: String = (0..MAX_FOOTNOTES).map(|i| format!("[^{i}]: n\n")).collect();
    let cites = format!("[^0][^{}][^late]\n\n", MAX_FOOTNOTES - 1);
    let text = format!("{cites}{defs}");
    let mut doc = IncrementalDoc::new(text.as_str());
    doc.update();
    let late = |doc: &IncrementalDoc| text_of(doc).contains("[^late]");
    assert_eq!(text_of(&doc), format!("^0^{}[^late]", MAX_FOOTNOTES - 1));
    // A definition past the limit is not a label: nothing is rebuilt.
    doc.append("[^late]: too late\n");
    doc.update();
    assert!(late(&doc) && doc.refreshed().is_empty());
    assert_eq!(doc.blocks(), parse(doc.source()));
    // Removing an earlier one makes room: the late label counts now.
    let shorter = doc.source().replacen("[^0]: n\n", "", 1);
    doc.set(&shorter);
    doc.update();
    assert!(!late(&doc) && doc.refreshed() == [0]);
    assert_eq!(doc.blocks(), parse(&shorter));
}

#[test]
fn past_the_limit_appends_that_keep_the_definitions_do_not_walk_them() {
    let defs: String = (0..=MAX_FOOTNOTES)
        .map(|i| format!("[^{i}]: n\n"))
        .collect();
    let mut doc = IncrementalDoc::new(format!("[^0]\n\n{defs}[^open]: a note"));
    doc.update();
    let scans = doc.label_scans();
    // Text streamed into the open definition, then a paragraph after it.
    stream(" that grows\n\nThen a paragraph citing[^0].", 3, |chunk| {
        doc.append(chunk);
        doc.update();
    });
    assert_eq!(doc.label_scans(), scans);
    assert_eq!(doc.blocks(), parse(doc.source()));
}

fn text_of(doc: &IncrementalDoc) -> String {
    text(para(&doc.blocks()[0]))
}
