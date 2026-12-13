// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown: ported v1 parser tests, per-block relayout, culling and bounds.

extern crate alloc;
use crate::canvas::Radii;
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::parse::{parse, parse_inlines, Block, BlockKind, MAX_NESTING, MAX_TABLE_COLUMNS};
use super::Markdown;
use crate::dirty::DirtyRect;
use crate::event::{Event, MouseButton};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{send, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::Signal;
use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
use crate::widgets::style::test_support::{
    fills, lines, paint_node, record, strokes, text_color, texts,
};

fn lay(view: &mut Markdown, w: f32) -> Size {
    view.layout(
        Constraints::new(Point::ZERO, Size::new(w, 100_000.0)),
        &mut crate::layout::LayoutCx::new(&mut FontContext::default()),
    )
}

fn paragraphs(n: usize, edited: Option<usize>) -> String {
    (0..n)
        .map(|i| match edited {
            Some(e) if e == i => format!("Paragraph {i} was edited.\n\n"),
            _ => format!("Paragraph {i} of the document.\n\n"),
        })
        .collect()
}

#[test]
fn inline_parsing() {
    let spans =
        parse_inlines("Text with **bold** and *italic* and `code` and [link](https://cellos.org)");
    assert!(spans.iter().any(|s| s.text == "bold" && s.bold));
    assert!(spans.iter().any(|s| s.text == "italic" && s.italic));
    assert!(spans.iter().any(|s| s.text == "code" && s.code));
    assert!(spans
        .iter()
        .any(|s| s.text == "link" && s.link.as_deref() == Some("https://cellos.org")));
}

#[test]
fn block_parsing() {
    let md = "# Title\n\n## Subtitle\n\nParagraph text\n\n```rust\nfn main() {}\n```\n\n- Item 1\n- Item 2\n\n> Quoted note\n\n---";
    let blocks = parse(md);
    let has = |f: &dyn Fn(&BlockKind) -> bool| blocks.iter().any(|b| f(&b.kind));
    assert!(has(
        &|k| matches!(k, BlockKind::Heading { level: 1, spans } if spans[0].text == "Title")
    ));
    assert!(has(
        &|k| matches!(k, BlockKind::Heading { level: 2, spans } if spans[0].text == "Subtitle")
    ));
    assert!(has(
        &|k| matches!(k, BlockKind::Code { lang, text } if lang == "rust" && text == "fn main() {}\n")
    ));
    let list = blocks.iter().find(|b| {
        matches!(
            b.kind,
            BlockKind::List {
                ordered: false,
                tight: true,
                ..
            }
        )
    });
    assert_eq!(list.map(|l| l.children.len()), Some(2));
    assert!(has(&|k| matches!(k, BlockKind::Quote)));
    assert!(has(&|k| matches!(k, BlockKind::Rule)));
}

#[test]
fn a_document_lays_out() {
    let md = "# Header 1\n\nHere is a paragraph with **bold** text.\n\n```python\nprint('hello')\n```\n\n- Bullet item";
    let size = lay(&mut Markdown::new(md), 400.0);
    assert!(size.w > 0.0 && size.h > 50.0);
}

#[test]
fn blocks_resolve_colours_from_the_theme() {
    let md = "# Title\n\nBody\n\n```\nlet x\n```\n\n- Item\n\n> Quote\n\n---";
    for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
        let buf = paint_node(&mut Markdown::new(md), theme);
        for text in ["Title", "Body", "let x", "Item"] {
            assert_eq!(text_color(&buf, text), Some(theme.text_primary()), "{text}");
        }
        assert_eq!(text_color(&buf, "•"), Some(theme.text_secondary()));
        assert_eq!(text_color(&buf, "Quote"), Some(theme.text_secondary()));
        let painted = fills(&buf);
        assert_eq!(painted[0].1, theme.surface());
        assert_eq!(painted[1].1, theme.accent());
        assert_eq!(strokes(&buf), [theme.border()]);
        assert_eq!(lines(&buf), [theme.divider()]);
    }
}

#[test]
fn editing_one_block_lays_out_only_that_block() {
    let source = Signal::new(paragraphs(50, None));
    let mut view = Markdown::new(&source);
    lay(&mut view, 400.0);
    assert_eq!(view.block_layouts(), 50);
    let dirty = Rc::new(RefCell::new(DirtyRect::new()));
    let _handles = view.collect_dirty_handles(dirty.clone());

    source.set(paragraphs(50, Some(25)));
    let mut font = FontContext::default();
    assert_eq!(
        dirty.borrow_mut().take(),
        None,
        "the probe marks what changed"
    );
    let probes = dirty.borrow_mut().take_measures();
    let resized = probes.iter().any(|p| p.changed(&mut font));
    assert!(!resized, "a same-height edit is a repaint");
    assert_eq!(view.block_layouts(), 51);
    let damage = dirty.borrow_mut().take().expect("a repaint");
    let block = view.doc.borrow().laid[25].clone();
    assert!(
        damage.y <= block.y && damage.y > view.doc.borrow().laid[24].y,
        "{damage:?}"
    );

    lay(&mut view, 400.0);
    assert_eq!(view.block_layouts(), 51, "the relayout reuses every block");
    lay(&mut view, 300.0);
    assert_eq!(
        view.block_layouts(),
        101,
        "a new width lays out every block"
    );
}

#[test]
fn paint_skips_blocks_outside_the_clip() {
    let mut view = Markdown::new(paragraphs(200, None));
    lay(&mut view, 400.0);
    let mut font = FontContext::default();
    let buf = record(|canvas| {
        canvas.push_clip(Rect::new(0.0, 0.0, 400.0, 60.0), Radii::ZERO);
        view.paint(&mut RenderCtx {
            canvas,
            font: &mut font,
            theme: &LIGHT_THEME,
            frame: Default::default(),
        });
    });
    let painted: Vec<String> = texts(&buf).into_iter().map(|(t, _)| t).collect();
    assert!(painted.iter().any(|t| t.starts_with("Paragraph")));
    assert!(
        painted.len() < 30,
        "painted {} lines for a 60px clip",
        painted.len()
    );
}

fn depth(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|b| 1 + depth(&b.children))
        .max()
        .unwrap_or(0)
}

#[test]
fn hostile_input_stays_bounded() {
    // Deep indentation is a code block, not a deep list.
    let indented = format!("{}- deep", " ".repeat(100_000));
    assert!(matches!(parse(&indented)[0].kind, BlockKind::Code { .. }));

    // Container markers past the nesting cap stay text.
    for marker in ["> ", "- ", "1. ", "> - "] {
        let deep = format!("{}deep", marker.repeat(10_000));
        let blocks = parse(&deep);
        assert!(depth(&blocks) <= MAX_NESTING + 1, "{marker:?}");
        let size = lay(&mut Markdown::new(deep), 800.0);
        assert!(size.h > 0.0);
    }
    let staircase: String = (0..2_000)
        .map(|i| format!("{}- {i}\n", "  ".repeat(i)))
        .collect();
    assert!(depth(&parse(&staircase)) <= MAX_NESTING + 1);

    let wide_header = |n: usize| format!("{}|\n{}|\n", "| a ".repeat(n), "|---".repeat(n));
    let table = parse(&wide_header(MAX_TABLE_COLUMNS));
    assert!(
        matches!(&table[0].kind, BlockKind::Table { align, .. } if align.len() == MAX_TABLE_COLUMNS)
    );
    let too_wide = parse(&wide_header(1_000));
    assert!(matches!(too_wide[0].kind, BlockKind::Paragraph(_)));
    let ragged = format!("| a | b |\n|---|---|\n{}|\n", "| x ".repeat(1_000));
    let BlockKind::Table { rows, .. } = &parse(&ragged)[0].kind else {
        panic!("a table");
    };
    assert_eq!(rows[1].len(), 2, "body rows keep the header's columns");

    let one_line = "**a** *b* `c` [d](e) ~~f~~ <g:h> www.i.org ".repeat(25_000); // ~1 MB
    let size = lay(&mut Markdown::new(one_line), 800.0);
    assert!(size.h > 0.0);

    let unclosed = format!("**{}", "x".repeat(1_000_000));
    assert_eq!(parse_inlines(&unclosed).len(), 1);
    let ticks: String = (1..2_000).map(|n| "`".repeat(n % 40 + 1) + "a").collect();
    assert!(!parse_inlines(&ticks).is_empty());
    let brackets = format!("{}{}", "[".repeat(100_000), "](x)".repeat(100_000));
    assert!(!parse_inlines(&brackets).is_empty());
    let parens = format!("[a]({}", "(".repeat(100_000));
    assert!(!parse_inlines(&parens).is_empty());
}

#[test]
fn a_link_handler_may_replace_the_document() {
    let source = Signal::new(String::from("[next](page-2)"));
    let target = source.clone();
    let mut view = Markdown::new(&source).on_link(move |url| target.set(format!("# {url}")));
    lay(&mut view, 400.0);
    let dirty = Rc::new(RefCell::new(DirtyRect::new()));
    let _handles = view.collect_dirty_handles(dirty);
    let pos = Point::new(4.0, 8.0);
    assert!(send(
        &mut view,
        &Event::MousePress {
            pos,
            button: MouseButton::Left
        }
    ));
    assert!(send(
        &mut view,
        &Event::MouseRelease {
            pos,
            button: MouseButton::Left
        }
    ));
    assert_eq!(*source.get(), "# page-2");
}

#[test]
fn a_long_code_block_paints_only_visible_lines() {
    let listing: String = (0..5_000).map(|i| format!("line {i}\n")).collect();
    let mut view = Markdown::new(format!("```\n{listing}```"));
    lay(&mut view, 400.0);
    let mut font = FontContext::default();
    let buf = record(|canvas| {
        canvas.push_clip(Rect::new(0.0, 0.0, 400.0, 60.0), Radii::ZERO);
        view.paint(&mut RenderCtx {
            canvas,
            font: &mut font,
            theme: &LIGHT_THEME,
            frame: Default::default(),
        });
    });
    assert!(
        texts(&buf).len() < 10,
        "painted {} lines",
        texts(&buf).len()
    );
}

#[test]
fn empty_inline_markers_make_no_spans() {
    for text in ["a``b[]c", "a****b", "a[](x)b", "`` ``"] {
        let spans = parse_inlines(text);
        assert!(
            spans.iter().all(|s| !s.text.is_empty()),
            "{text:?}: {spans:?}"
        );
    }
}
