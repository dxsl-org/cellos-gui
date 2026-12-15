// SPDX-License-Identifier: MIT OR Apache-2.0
//! Differential test of the Markdown parser against pulldown-cmark (GFM
//! tables, strikethrough and task lists on): block kinds, list tightness,
//! table alignment and the flattened text of every leaf must agree on the
//! corpus in `tests/data/markdown`. Known divergences are listed with their
//! reason; a listed example that starts agreeing fails the test too, so the
//! list stays true. Footnotes are compared on their own corpus, with
//! pulldown-cmark's GFM footnotes on.

use lipos::markdown::{parse, Block, BlockKind, ColumnAlign};
use pulldown_cmark::{Alignment, Event, Options, Parser, Tag, TagEnd};

/// A block reduced to what both parsers must agree on.
#[derive(Debug, PartialEq)]
struct N {
    kind: String,
    text: String,
    children: Vec<N>,
}

impl N {
    fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            text: String::new(),
            children: Vec::new(),
        }
    }
}

/// Examples (by exact text) where the parsers differ on purpose.
const KNOWN: &[(&str, &str)] = &[
    (
        "\\[foo]: /url \"not a reference\"",
        "reference definitions are not supported (they let later text change earlier blocks)",
    ),
    (
        "```\nopen fence\n\n  ",
        "an unclosed code block drops its trailing blank lines, so its source range reproduces it",
    ),
    (
        "- ```\n  in an item\n\n- next\n",
        "an unclosed code block drops its trailing blank lines, so its source range reproduces it",
    ),
    (
        "[^]: empty\n\n[^] and [^ ]",
        "a blank footnote label is no label, as a blank link label is none",
    ),
];

/// pulldown-cmark leaves out the `\n` of a code or HTML block's last line at
/// the end of the input; Lipos keeps every line's `\n`.
fn trim_last_newline(n: &mut N) {
    if matches!(n.kind.as_str(), "code" | "html") && n.text.ends_with('\n') {
        n.text.pop();
    }
}

fn ours(md: &str) -> Vec<N> {
    parse(md).iter().map(our_block).collect()
}

/// A label as both parsers match it.
fn normalize(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The text of `spans`, a footnote reference as `^label`.
fn flat(spans: &[lipos::widgets::TextSpan]) -> String {
    spans
        .iter()
        .map(|s| match s.link.as_deref().filter(|_| s.superscript) {
            Some(link) => format!("^{}", link.trim_start_matches("#fn-")),
            None => s.text.clone(),
        })
        .collect()
}

fn align(a: &[ColumnAlign]) -> String {
    a.iter()
        .map(|a| match a {
            ColumnAlign::None => '-',
            ColumnAlign::Left => 'l',
            ColumnAlign::Center => 'c',
            ColumnAlign::Right => 'r',
        })
        .collect()
}

fn our_block(b: &Block) -> N {
    let mut n = match &b.kind {
        BlockKind::Paragraph(spans) => N {
            text: flat(spans),
            ..N::new("p")
        },
        BlockKind::Heading { level, spans } => N {
            text: flat(spans),
            ..N::new(format!("h{level}"))
        },
        BlockKind::List {
            ordered,
            start,
            tight,
        } => {
            let has_para = b.children.iter().any(|item| {
                item.children
                    .iter()
                    .any(|c| matches!(c.kind, BlockKind::Paragraph(_)))
            });
            let tight = *tight || !has_para;
            let base = if *ordered {
                format!("ol{start}")
            } else {
                String::from("ul")
            };
            N::new(format!("{base} {}", if tight { "tight" } else { "loose" }))
        }
        BlockKind::Item { task } => N::new(match task {
            None => "li",
            Some(false) => "li[ ]",
            Some(true) => "li[x]",
        }),
        BlockKind::Quote => N::new("quote"),
        BlockKind::Code { text, .. } => {
            let mut n = N {
                text: text.clone(),
                ..N::new("code")
            };
            trim_last_newline(&mut n);
            n
        }
        BlockKind::Html(text) => {
            let mut n = N {
                text: text.clone(),
                ..N::new("html")
            };
            trim_last_newline(&mut n);
            n
        }
        BlockKind::Table { align: a, rows } => N {
            children: rows
                .iter()
                .map(|row| N {
                    children: row
                        .iter()
                        .map(|cell| N {
                            text: flat(cell),
                            ..N::new("cell")
                        })
                        .collect(),
                    ..N::new("row")
                })
                .collect(),
            ..N::new(format!("table {}", align(a)))
        },
        BlockKind::Rule => N::new("hr"),
        BlockKind::FootnoteDefinition { label } => N::new(format!("fn {label}")),
        other => panic!("unexpected block {other:?}"),
    };
    n.children.extend(b.children.iter().map(our_block));
    n
}

/// pulldown-cmark's blocks, with GFM tables, strikethrough, task lists and
/// `extra` on.
fn theirs(md: &str, extra: Options) -> Vec<N> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | extra;
    let mut stack = vec![N::new("doc")];
    // Per open node: an item's inline text goes to an implicit paragraph
    // (pulldown-cmark leaves paragraphs out of tight items); a list records
    // whether any item has a real paragraph.
    let mut open_p = vec![false];
    let mut loose = vec![false];
    let inline = |stack: &mut Vec<N>, open_p: &mut Vec<bool>, text: &str| {
        let top = stack.last_mut().expect("doc");
        if top.kind.starts_with("li") {
            if !*open_p.last().expect("parallel") {
                top.children.push(N::new("p"));
                *open_p.last_mut().expect("parallel") = true;
            }
            top.children.last_mut().expect("pushed").text.push_str(text);
        } else {
            top.text.push_str(text);
        }
    };
    for event in Parser::new_ext(md, options) {
        match event {
            Event::Start(tag) => {
                let kind = match &tag {
                    Tag::Paragraph => {
                        if stack.last().is_some_and(|n| n.kind.starts_with("li")) {
                            let list = stack.len() - 2;
                            loose[list] = true;
                        }
                        String::from("p")
                    }
                    Tag::Heading { level, .. } => format!("h{}", *level as u8),
                    Tag::BlockQuote(_) => String::from("quote"),
                    Tag::CodeBlock(_) => String::from("code"),
                    Tag::HtmlBlock => String::from("html"),
                    Tag::List(Some(start)) => format!("ol{start}"),
                    Tag::List(None) => String::from("ul"),
                    Tag::Item => String::from("li"),
                    Tag::Table(a) => {
                        let a: Vec<ColumnAlign> = a
                            .iter()
                            .map(|a| match a {
                                Alignment::None => ColumnAlign::None,
                                Alignment::Left => ColumnAlign::Left,
                                Alignment::Center => ColumnAlign::Center,
                                Alignment::Right => ColumnAlign::Right,
                            })
                            .collect();
                        format!("table {}", align(&a))
                    }
                    Tag::TableHead | Tag::TableRow => String::from("row"),
                    Tag::TableCell => String::from("cell"),
                    Tag::FootnoteDefinition(label) => format!("fn {}", normalize(label)),
                    // Inline tags only style text.
                    _ => continue,
                };
                if let Some(p) = open_p.last_mut() {
                    *p = false;
                }
                stack.push(N::new(kind));
                open_p.push(false);
                loose.push(false);
            }
            Event::End(end) => {
                let block = matches!(
                    end,
                    TagEnd::Paragraph
                        | TagEnd::Heading(_)
                        | TagEnd::BlockQuote(_)
                        | TagEnd::CodeBlock
                        | TagEnd::HtmlBlock
                        | TagEnd::List(_)
                        | TagEnd::Item
                        | TagEnd::Table
                        | TagEnd::TableHead
                        | TagEnd::TableRow
                        | TagEnd::TableCell
                        | TagEnd::FootnoteDefinition
                );
                if !block {
                    continue;
                }
                let mut node = stack.pop().expect("balanced");
                trim_last_newline(&mut node);
                open_p.pop();
                let was_loose = loose.pop().expect("parallel");
                if matches!(end, TagEnd::List(_)) {
                    node.kind = format!(
                        "{} {}",
                        node.kind,
                        if was_loose { "loose" } else { "tight" }
                    );
                }
                stack.last_mut().expect("doc").children.push(node);
            }
            Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) | Event::Html(t) => {
                inline(&mut stack, &mut open_p, &t)
            }
            Event::Rule => {
                if let Some(p) = open_p.last_mut() {
                    *p = false;
                }
                stack.last_mut().expect("doc").children.push(N::new("hr"));
            }
            Event::FootnoteReference(label) => {
                inline(&mut stack, &mut open_p, &format!("^{}", normalize(&label)))
            }
            Event::SoftBreak => inline(&mut stack, &mut open_p, " "),
            Event::HardBreak => inline(&mut stack, &mut open_p, "\n"),
            Event::TaskListMarker(checked) => {
                let item = stack
                    .iter_mut()
                    .rev()
                    .find(|n| n.kind == "li")
                    .expect("task in an item");
                item.kind = String::from(if checked { "li[x]" } else { "li[ ]" });
            }
            _ => {}
        }
    }
    stack.pop().expect("doc").children
}

/// One line: `kind "text" [children]`.
fn show(nodes: &[N]) -> String {
    nodes
        .iter()
        .map(|n| {
            let mut s = n.kind.clone();
            if !n.text.is_empty() {
                s += &format!(" {:?}", n.text);
            }
            if !n.children.is_empty() {
                s += &format!(" [{}]", show(&n.children));
            }
            s
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn corpus() -> Vec<String> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/markdown");
    let spec = std::fs::read_to_string(format!("{dir}/spec.txt")).expect("spec corpus");
    let mut examples: Vec<String> = spec.split("\n@@@@\n").map(String::from).collect();
    for chat in ["chat-1.md", "chat-2.md", "chat-3.md"] {
        examples.push(std::fs::read_to_string(format!("{dir}/{chat}")).expect("chat corpus"));
    }
    examples
}

/// Footnote examples: definitions before and after their references, in
/// containers, with several blocks, and references that stay text.
const FOOTNOTES: &[&str] = &[
    "Cited[^1] twice[^1].\n\n[^1]: The note.",
    "[^1]: Defined first.\n\nThen cited[^1].",
    "Undefined[^x] stays text.",
    "[^a]: One\n    continued.\n\n    Two *em*.\n\n        code\n\nAfter[^a].",
    "Para\n[^a]: interrupts it.\n\nref[^a]",
    "[^lazy]: first\ncontinued lazily\n\nref[^lazy]",
    "[^Speed Note]: fast\n\nref[^speed   note] and[^SPEED NOTE]",
    "> quote[^q]\n>\n> [^q]: in a quote",
    "- item[^i]\n\n[^i]: note\n\n    - a list in it",
    "[^1](https://x.org) link wins\n\n[^1]: n",
    "![^1] bang\n\n[^1]: n",
    "| a | b |\n|---|---|\n| c[^t] | d |\n\n[^t]: in a table",
    "x[^a][^b] *y[^a]*\n\n[^a]: 1\n[^b]: 2",
    "[^dup]: one\n[^dup]: two\n\nr[^dup]",
    "[^a]: one\n[^b]: two\n\n[^b][^a]",
    "`[^a]` and \\[^a] are not\n\n[^a]: n",
    "[^]: empty\n\n[^] and [^ ]",
];

#[test]
fn footnotes_match_pulldown_cmark() {
    let failures = differences(FOOTNOTES.iter().copied(), Options::ENABLE_FOOTNOTES);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The examples where the parsers differ and are not listed in `KNOWN`, and
/// those listed that agree.
fn differences<'a>(examples: impl Iterator<Item = &'a str>, extra: Options) -> Vec<String> {
    let mut failures = Vec::new();
    for md in examples {
        let known = KNOWN.iter().find(|(text, _)| *text == md);
        let (a, b) = (ours(md), theirs(md, extra));
        match (a == b, known) {
            (true, Some(_)) => failures.push(format!("listed as divergent but agrees:\n{md}\n")),
            (false, None) => failures.push(format!(
                "{md:?}\n  ours:   {}\n  theirs: {}",
                show(&a),
                show(&b)
            )),
            _ => {}
        }
    }
    failures
}

#[test]
fn blocks_and_text_match_pulldown_cmark() {
    let examples = corpus();
    let failures = differences(examples.iter().map(String::as_str), Options::empty());
    assert!(
        examples.len() > 300,
        "corpus has {} examples",
        examples.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} examples differ:\n{}",
        failures.len(),
        examples.len(),
        failures.join("\n")
    );
}
