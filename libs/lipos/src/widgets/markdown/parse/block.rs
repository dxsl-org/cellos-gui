// SPDX-License-Identifier: MIT OR Apache-2.0
//! The block pass: lines go through a stack of open blocks (CommonMark
//! appendix "A parsing strategy"); each line continues, closes or opens them.
//!
//! The parser also records checkpoints: line starts at which every block
//! before them was closed by a *complete* line (one ending in `\n`): by an
//! earlier line, with no block open at the line start (`fresh`), or by this
//! line itself. Parsing `source[checkpoint..]` alone and appending the result
//! gives the same blocks as parsing the whole source, as long as the text
//! before the checkpoint (and, unless `fresh`, its own line) is unchanged.

extern crate alloc;
use alloc::{string::String, vec, vec::Vec};

use super::footnote::Labels;
use super::line::{self, Line};
use super::starts::{list_item, task_marker};
use super::tree::Cont;
use super::{html, Block, ColumnAlign, MAX_NESTING};

pub(super) enum Kind {
    Document,
    Quote,
    List {
        ordered: bool,
        mark: u8,
        start: u32,
    },
    /// `content`: columns of indent a continuation line needs.
    Item {
        content: usize,
        task: Option<bool>,
    },
    /// A footnote definition; continuation lines are indented 4 columns.
    Footnote {
        /// Normalized.
        label: String,
    },
    /// Where its last line starts (source offset, text offset), and the end
    /// before that line: a table header may take the last line away.
    Paragraph {
        last_line: usize,
        last_text: usize,
        prev_end: (usize, u32),
        lines: u32,
    },
    Heading {
        level: u8,
    },
    /// `closed`: ended by a closing fence (else its trailing blank lines go).
    Fenced {
        ch: u8,
        len: usize,
        indent: usize,
        info: String,
        closed: bool,
    },
    Indented,
    Html {
        kind: u8,
    },
    Table {
        align: Vec<ColumnAlign>,
        rows: Vec<String>,
    },
    Rule,
}

pub(super) struct Node {
    pub kind: Kind,
    pub parent: usize,
    pub children: Vec<usize>,
    pub start: usize,
    pub end: usize,
    pub start_line: u32,
    /// Last line with content (blank lines at the end not counted).
    pub end_line: u32,
    pub text: String,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Checkpoint {
    pub offset: usize,
    /// Top-level blocks before it.
    pub blocks: usize,
    /// No block was open at this line start.
    pub fresh: bool,
}

pub(super) struct Parser {
    pub nodes: Vec<Node>,
    /// Open blocks; `stack[0]` is the document.
    pub stack: Vec<usize>,
    pub line_no: u32,
    /// In source order.
    pub checkpoints: Vec<Checkpoint>,
    /// The line start the parse stopped at, if it did.
    pub stopped: Option<usize>,
}

impl Parser {
    /// Parse `src[from..]`; `from` must be a checkpoint (or 0). Ranges are
    /// offsets into `src`. The parse stops early at the first line start in
    /// `stops` (ascending) where no block is open.
    pub fn run(src: &str, from: usize, stops: &[usize]) -> Self {
        let doc = Node::new(Kind::Document, 0, from, 0);
        let mut p = Parser {
            nodes: vec![doc],
            stack: vec![0],
            line_no: 0,
            checkpoints: Vec::new(),
            stopped: None,
        };
        let (mut start, mut complete, mut stop) = (from, true, 0);
        while start < src.len() {
            if p.stack.len() == 1 {
                p.checkpoint(start, true);
                while stops.get(stop).is_some_and(|&s| s < start) {
                    stop += 1;
                }
                if stops.get(stop) == Some(&start) {
                    p.stopped = Some(start);
                    return p;
                }
            }
            let (mut end, next) = match src[start..].find('\n') {
                Some(i) => (start + i, start + i + 1),
                None => (src.len(), src.len()),
            };
            complete = next > end;
            if complete && src.as_bytes()[start..end].last() == Some(&b'\r') {
                end -= 1;
            }
            p.line(Line::new(&src[start..end], start), complete);
            p.line_no += 1;
            start = next;
        }
        if complete && p.stack.len() == 1 {
            p.checkpoint(src.len(), true);
        }
        p
    }

    pub(super) fn checkpoint(&mut self, offset: usize, fresh: bool) {
        let blocks = self.nodes[0].children.len();
        if self.checkpoints.last().is_some_and(|c| c.offset == offset) {
            self.checkpoints.pop();
        }
        self.checkpoints.push(Checkpoint {
            offset,
            blocks,
            fresh,
        });
    }

    /// The blocks, references resolved against `labels`, and the labels
    /// each top-level block mentions.
    pub fn into_blocks(self, labels: &Labels) -> (Vec<Block>, Vec<Vec<String>>) {
        super::build::build(self.nodes, labels)
    }

    /// The (normalized) labels of the footnotes defined in the parsed text.
    pub fn defined(&self) -> impl Iterator<Item = &str> {
        self.nodes.iter().filter_map(|n| match &n.kind {
            Kind::Footnote { label } => Some(label.as_str()),
            _ => None,
        })
    }

    fn line(&mut self, mut ln: Line, complete: bool) {
        let mut matched = 0;
        let mut marked = None;
        for i in 1..self.stack.len() {
            let id = self.stack[i];
            match self.cont(id, &mut ln) {
                Cont::Fail => break,
                Cont::Match(m) => {
                    matched = i;
                    if m {
                        marked = Some(id);
                    }
                }
                Cont::Closed => {
                    if let Kind::Fenced { closed, .. } = &mut self.nodes[id].kind {
                        *closed = true;
                    }
                    self.extend(id, &ln);
                    self.stack.truncate(i);
                    return;
                }
            }
        }
        let mut closed = matched == self.stack.len() - 1;
        let mut container = self.stack[matched];
        let mut depth = matched;
        // The line is used up; extend this block to it.
        let mut done = None;
        let mut force_paragraph = false;
        while !matches!(
            self.nodes[container].kind,
            Kind::Fenced { .. } | Kind::Indented | Kind::Html { .. }
        ) {
            // Indented code and kind-7 HTML cannot interrupt a paragraph (even
            // a lazy one) or a table this line continues; the list-item
            // limits apply to paragraphs only. A table this line does not
            // continue limits nothing: it closes either way, so the line
            // parses as it would after a checkpoint.
            let tip = *self.stack.last().unwrap_or(&0);
            let in_para = self.is_paragraph(container);
            let in_text = in_para || matches!(self.nodes[container].kind, Kind::Table { .. });
            let tip_para = self.is_paragraph(tip) || in_text;
            let start = ln.abs();
            if ln.indent >= 4 {
                if !tip_para && !ln.blank && !force_paragraph {
                    ln.advance(4, true);
                    self.close_unmatched(&mut closed, matched, &ln, complete);
                    container = self.add(Kind::Indented, start, &ln, complete);
                }
                break;
            }
            let Some(first) = ln.peek(0).filter(|_| !force_paragraph) else {
                break;
            };
            if !b"#`~*+_=<>-|:0123456789[".contains(&first) {
                break;
            }
            if first == b'>' && depth < MAX_NESTING {
                ln.advance_to_nonspace();
                ln.advance(1, false);
                if ln.on_space() {
                    ln.advance(1, true);
                }
                self.close_unmatched(&mut closed, matched, &ln, complete);
                container = self.add(Kind::Quote, start, &ln, complete);
                marked = Some(container);
                depth += 1;
                continue;
            }
            let unmatched = (&mut closed, matched);
            if let Some(id) = self.open_footnote(&mut ln, start, depth, unmatched, complete) {
                (container, marked, depth) = (id, Some(id), depth + 1);
                continue;
            }
            if let Some((level, content)) = line::atx_heading(ln.rest()) {
                self.close_unmatched(&mut closed, matched, &ln, complete);
                let id = self.add(Kind::Heading { level }, start, &ln, complete);
                self.nodes[id].text.push_str(content);
                self.stack.pop();
                done = Some(id);
                break;
            }
            if let Some((ch, len, info)) = line::fence_open(ln.rest()) {
                self.close_unmatched(&mut closed, matched, &ln, complete);
                let info = String::from(info);
                let indent = ln.indent;
                let kind = Kind::Fenced {
                    ch,
                    len,
                    indent,
                    info,
                    closed: false,
                };
                done = Some(self.add(kind, start, &ln, complete));
                break;
            }
            let lazy_para = !closed && self.is_paragraph(tip);
            if let Some(kind) = html::block_start(ln.rest(), in_text || lazy_para) {
                self.close_unmatched(&mut closed, matched, &ln, complete);
                container = self.add(Kind::Html { kind }, start, &ln, complete);
                break;
            }
            if in_para {
                if let Some(id) = self.table_head(container, &ln, complete) {
                    done = Some(id);
                    break;
                }
                if let Some(level) = line::setext_underline(ln.rest()) {
                    let node = &mut self.nodes[container];
                    node.kind = Kind::Heading { level };
                    self.stack.pop();
                    done = Some(container);
                    break;
                }
            }
            if line::thematic_break(ln.rest()) {
                self.close_unmatched(&mut closed, matched, &ln, complete);
                let id = self.add(Kind::Rule, start, &ln, complete);
                self.stack.pop();
                done = Some(id);
                break;
            }
            if depth + 1 < MAX_NESTING {
                if let Some((marker, content)) = list_item(&mut ln, in_para) {
                    self.close_unmatched(&mut closed, matched, &ln, complete);
                    let tip = *self.stack.last().unwrap_or(&0);
                    let same = matches!(self.nodes[tip].kind,
                        Kind::List { ordered, mark, .. } if ordered == marker.ordered && mark == marker.mark);
                    if !same {
                        let (ordered, mark, start_no) = (marker.ordered, marker.mark, marker.start);
                        let kind = Kind::List {
                            ordered,
                            mark,
                            start: start_no,
                        };
                        self.add(kind, start, &ln, complete);
                        depth += 1;
                    }
                    let task = task_marker(&mut ln);
                    force_paragraph = task.is_some();
                    container = self.add(Kind::Item { content, task }, start, &ln, complete);
                    marked = Some(container);
                    depth += 1;
                    continue;
                }
            }
            break;
        }
        if let Some(id) = done {
            self.extend(id, &ln);
            return;
        }
        let tip = *self.stack.last().unwrap_or(&0);
        if !closed && !ln.blank && self.is_paragraph(tip) {
            // Lazy continuation: the unmatched containers stay open.
            self.add_paragraph_line(tip, &ln);
            self.extend(tip, &ln);
            return;
        }
        self.close_unmatched(&mut closed, matched, &ln, complete);
        let target = match &self.nodes[container].kind {
            Kind::Fenced { .. } | Kind::Indented | Kind::Html { .. } => {
                let node = &mut self.nodes[container];
                ln.push_rest(&mut node.text);
                node.text.push('\n');
                if let Kind::Html { kind } = node.kind {
                    if html::block_end(kind, &ln.text[ln.pos..]) {
                        self.stack.pop();
                    }
                }
                // Ranges end at the last line with content, but a blank line
                // inside code or HTML still counts for list tightness.
                if ln.blank {
                    if !matches!(self.nodes[container].kind, Kind::Indented) {
                        self.touch_line(container);
                    }
                    marked
                } else {
                    Some(container)
                }
            }
            Kind::Paragraph { .. } => {
                self.add_paragraph_line(container, &ln);
                Some(container)
            }
            Kind::Table { .. } => {
                let row = String::from(ln.rest());
                if let Kind::Table { rows, .. } = &mut self.nodes[container].kind {
                    rows.push(row);
                }
                Some(container)
            }
            _ if !ln.blank => {
                let start = ln.abs();
                ln.advance_to_nonspace();
                let kind = Kind::Paragraph {
                    last_line: 0,
                    last_text: 0,
                    prev_end: (0, 0),
                    lines: 0,
                };
                let id = self.add(kind, start, &ln, complete);
                self.add_paragraph_line(id, &ln);
                Some(id)
            }
            _ => marked,
        };
        if let Some(id) = target {
            self.extend(id, &ln);
        }
    }
}
