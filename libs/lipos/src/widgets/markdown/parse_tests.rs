// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parser: incremental append equals a one-shot parse, source ranges, inline
//! styles and the shared `MarkdownSource`.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};

use super::parse::{
    parse, parse_alone, parse_inlines, Block, BlockKind, ColumnAlign, IncrementalDoc,
};
use super::{Markdown, MarkdownSource};
use crate::font_context::FontContext;
use crate::layout::{Constraints, LayoutCx, Point, Size};
use crate::node::Node;

const SPEC: &str = include_str!("../../../tests/data/markdown/spec.txt");
const CHATS: [&str; 3] = [
    include_str!("../../../tests/data/markdown/chat-1.md"),
    include_str!("../../../tests/data/markdown/chat-2.md"),
    include_str!("../../../tests/data/markdown/chat-3.md"),
];

/// Documents of a few hundred bytes to a few KB: the chats, and the spec
/// examples in groups (so the blocks of one example meet the next).
fn corpus() -> Vec<String> {
    let examples: Vec<&str> = SPEC.split("\n@@@@\n").collect();
    let mut docs: Vec<String> = examples
        .chunks(12)
        .map(|group| group.join("\n\n"))
        .collect();
    docs.extend(CHATS.iter().map(|c| String::from(*c)));
    docs.push(CHATS.join(""));
    // Footnotes: definitions change how earlier references parse.
    docs.push(String::from(super::footnote_tests::NOTES));
    docs.push(format!("{}\n\n{}", super::footnote_tests::NOTES, CHATS[0]));
    docs
}

/// xorshift64*: deterministic, seedable.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
}

/// `text` cut into chunks of 1–40 bytes, moved forward to char boundaries.
fn chunks<'a>(text: &'a str, rng: &mut Rng) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let mut end = (at + 1 + rng.below(40)).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        out.push(&text[at..end]);
        at = end;
    }
    out
}

#[test]
fn append_in_random_chunks_equals_one_shot() {
    let docs = corpus();
    for seed in 0..500u64 {
        let mut rng = Rng::new(seed);
        let text = &docs[seed as usize % docs.len()];
        let mut doc = IncrementalDoc::default();
        for chunk in chunks(text, &mut rng) {
            doc.append(chunk);
            // Some appends coalesce before a parse, as between frames.
            if rng.below(3) > 0 {
                doc.update();
                assert_eq!(
                    doc.blocks(),
                    parse(doc.source()),
                    "seed {seed} at {}",
                    doc.source().len()
                );
            }
        }
        doc.update();
        assert_eq!(doc.blocks(), parse(text), "seed {seed}");
    }
}

/// Byte offset of a char boundary near `at`.
fn boundary(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[test]
fn edits_anywhere_equal_one_shot() {
    const INSERTS: &[&str] = &[
        "\n",
        "\n\n",
        "- ",
        "> ",
        "1. ",
        "```\n",
        "# ",
        "**",
        "`",
        "| a | b |\n|---|---|\n",
        "    ",
        "para",
        "---\n",
        "<div>\n",
        "]",
        "[x](y)",
        "[^safe]",
        "[^list]: ",
        "[^new]",
        "\n[^new]: note\n",
    ];
    let docs = corpus();
    for seed in 0..300u64 {
        let mut rng = Rng::new(seed ^ 0xED17);
        let mut text = docs[seed as usize % docs.len()].clone();
        let mut doc = IncrementalDoc::new(text.as_str());
        doc.update();
        for _ in 0..20 {
            let at = boundary(&text, rng.below(text.len() + 1));
            if rng.below(2) == 0 {
                text.insert_str(at, INSERTS[rng.below(INSERTS.len())]);
            } else {
                let end = boundary(&text, (at + rng.below(30)).min(text.len()));
                text.replace_range(at..end.max(at), "");
            }
            doc.set(&text);
            if rng.below(4) > 0 {
                doc.update();
                assert_eq!(doc.blocks(), parse(&text), "seed {seed}: {text:?}");
            }
        }
        doc.update();
        assert_eq!(doc.blocks(), parse(&text), "seed {seed}");
    }
}

#[test]
fn an_edit_inside_reparses_only_its_blocks() {
    let paragraphs = |edited: &str| -> String {
        (0..2_000)
            .map(|i| {
                if i == 1_000 {
                    format!("{edited}\n\n")
                } else {
                    format!("Paragraph {i}.\n\n")
                }
            })
            .collect()
    };
    let mut doc = IncrementalDoc::new(paragraphs("Middle"));
    doc.update();
    doc.set(&paragraphs("Middle, edited"));
    doc.update();
    assert!(doc.reparsed() < 64, "reparsed {} bytes", doc.reparsed());
    assert_eq!((doc.changed(), doc.replaced()), (1_000..1_001, 1));
    assert_eq!(doc.blocks(), parse(&paragraphs("Middle, edited")));
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

#[test]
fn append_reparses_only_tail() {
    let text = CHATS.join("\n").repeat(8);
    let mut rng = Rng::new(7);
    let mut doc = IncrementalDoc::default();
    let (mut reparsed, mut full) = (0, 0);
    for chunk in chunks(&text, &mut rng) {
        let before = doc.source().len();
        // An append can reach back to the last line and the block open where
        // it starts (a block started on the last line may yet not close it).
        let last_line = line_start(doc.source(), before);
        let open = doc
            .blocks()
            .iter()
            .rev()
            .find(|b| b.source.start < last_line);
        let bound = open.map_or(0, |b| line_start(doc.source(), b.source.start));
        doc.append(chunk);
        doc.update();
        let len = doc.source().len();
        assert!(
            doc.reparsed() <= len - bound,
            "{} > {} at {before}",
            doc.reparsed(),
            len - bound
        );
        reparsed += doc.reparsed();
        full += len;
    }
    assert_eq!(doc.blocks(), parse(&text));
    assert!(reparsed * 20 < full, "reparsed {reparsed} of {full} bytes");
}

/// Every range lies in its parent's, in order, on char boundaries.
fn check_ranges(src: &str, blocks: &[Block], within: core::ops::Range<usize>) {
    let mut at = within.start;
    for b in blocks {
        let r = &b.source;
        assert!(
            at <= r.start && r.start <= r.end && r.end <= within.end,
            "{r:?} in {within:?}"
        );
        assert!(src.is_char_boundary(r.start) && src.is_char_boundary(r.end));
        check_ranges(src, &b.children, r.clone());
        at = r.end;
    }
}

#[test]
fn block_ranges_slice_source() {
    for src in corpus() {
        let blocks = parse(&src);
        check_ranges(&src, &blocks, 0..src.len());
        // References resolve against definitions anywhere in the document.
        for block in &blocks {
            let alone = parse_alone(&src, block.source.clone());
            let at = &src[block.source.clone()];
            assert_eq!(alone, core::slice::from_ref(block), "{at:?}");
        }
    }
    let src = "> quote\n> more\n\n- a\n- b\n\n```\ncode\n```\n";
    let ranges: Vec<_> = parse(src).iter().map(|b| &src[b.source.clone()]).collect();
    assert_eq!(ranges, ["> quote\n> more", "- a\n- b", "```\ncode\n```"]);
}

#[test]
fn inline_styles_links_and_images() {
    let spans = parse_inlines(
        "***both*** ~~gone~~ [*it*](u \"t\") ![alt *x*](i.png) <a@b.co> www.x.org/p). \\*no\\*",
    );
    let find = |text: &str| {
        spans
            .iter()
            .find(|s| s.text == text)
            .unwrap_or_else(|| panic!("{text}: {spans:?}"))
    };
    assert!(find("both").bold && find("both").italic);
    assert!(find("gone").strike);
    let it = find("it");
    assert!(it.italic && it.link.as_deref() == Some("u"));
    let image = find("alt x");
    assert_eq!(image.image.as_deref(), Some("i.png"));
    assert_eq!(find("a@b.co").link.as_deref(), Some("mailto:a@b.co"));
    assert_eq!(
        find("www.x.org/p").link.as_deref(),
        Some("http://www.x.org/p")
    );
    assert!(spans
        .last()
        .is_some_and(|s| s.text.ends_with(" *no*") && !s.italic));

    let hard = parse_inlines("one  \ntwo\\\nthree\nfour");
    assert_eq!(hard[0].text, "one\ntwo\nthree four");
}

#[test]
fn tasks_tables_and_lists() {
    let blocks =
        parse("3. a\n4. b\n\n- [x] done\n- [ ] todo\n\n| l | c | r |\n|:--|:-:|--:|\n| 1 |");
    assert!(matches!(
        blocks[0].kind,
        BlockKind::List {
            ordered: true,
            start: 3,
            tight: true
        }
    ));
    let tasks: Vec<_> = blocks[1].children.iter().map(|i| i.kind.clone()).collect();
    assert_eq!(
        tasks,
        [
            BlockKind::Item { task: Some(true) },
            BlockKind::Item { task: Some(false) }
        ]
    );
    let BlockKind::Table { align, rows } = &blocks[2].kind else {
        panic!("{:?}", blocks[2]);
    };
    assert_eq!(
        align,
        &[ColumnAlign::Left, ColumnAlign::Center, ColumnAlign::Right]
    );
    assert_eq!(rows[1].len(), 3);
    assert!(rows[1][1].is_empty());
}

#[test]
fn editing_the_line_that_closed_a_block_reopens_it() {
    // `# Head` closes the paragraph; as `#Head` it continues it.
    let mut doc = IncrementalDoc::new("# One\n\nPara\n# Head\n\nTail\n");
    doc.update();
    assert!(doc.set("# One\n\nPara\n#Head\n\nTail\n"));
    doc.update();
    assert_eq!(doc.blocks(), parse("# One\n\nPara\n#Head\n\nTail\n"));
    assert_eq!((doc.changed(), doc.replaced()), (1..2, 2));
}

fn lay(view: &mut Markdown) -> Size {
    view.layout(
        Constraints::new(Point::ZERO, Size::new(400.0, 100_000.0)),
        &mut LayoutCx::new(&mut FontContext::default()),
    )
}

#[test]
fn a_shared_source_streams_into_the_widget() {
    let source = MarkdownSource::new("");
    let mut view = Markdown::from_source(&source);
    let paragraphs: String = (0..40)
        .map(|i| format!("Paragraph {i} of the reply.\n\n"))
        .collect();
    source.append(&paragraphs);
    lay(&mut view);
    assert_eq!(view.block_layouts(), 40);
    let version = source.version();
    for token in ["The ", "last ", "one."] {
        source.append(token);
        lay(&mut view);
    }
    assert_eq!(source.version(), version + 3);
    assert_eq!(
        view.block_layouts(),
        43,
        "each append lays out only the open block"
    );
    assert_eq!(source.first_changed_block(), 40);
    assert_eq!(&*source.blocks(), &parse(&source.text())[..]);

    let mut copy = Markdown::new(String::from(&*source.text()));
    assert_eq!(lay(&mut copy), lay(&mut view));
}
