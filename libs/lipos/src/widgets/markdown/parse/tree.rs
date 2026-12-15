// SPDX-License-Identifier: MIT OR Apache-2.0
//! The block pass's tree of open blocks: continuing, opening and closing
//! them, and the source ranges they reach.

extern crate alloc;
use alloc::{string::String, vec, vec::Vec};

use super::block::{Kind, Node, Parser};
use super::line::{self, is_space, Line};
use super::table;

pub(super) enum Cont {
    Fail,
    /// Matched; `true` when a `>` marker was consumed.
    Match(bool),
    /// A closing fence used the whole line.
    Closed,
}

impl Parser {
    /// Does `ln` continue open block `id`? Consumes its markers if so.
    pub(super) fn cont(&mut self, id: usize, ln: &mut Line) -> Cont {
        let node = &self.nodes[id];
        match node.kind {
            Kind::Quote => {
                if ln.indent >= 4 || ln.peek(0) != Some(b'>') {
                    return Cont::Fail;
                }
                ln.advance_to_nonspace();
                ln.advance(1, false);
                if ln.on_space() {
                    ln.advance(1, true);
                }
                Cont::Match(true)
            }
            Kind::List { .. } => Cont::Match(false),
            Kind::Item { content, .. } => {
                if ln.blank {
                    if node.children.is_empty() {
                        return Cont::Fail;
                    }
                    ln.advance_to_nonspace();
                } else if ln.indent >= content {
                    ln.advance(content, true);
                } else {
                    return Cont::Fail;
                }
                Cont::Match(false)
            }
            // Blank lines stay in a definition, even before its first block.
            Kind::Footnote { .. } => {
                if ln.blank {
                    ln.advance_to_nonspace();
                } else if ln.indent >= 4 {
                    ln.advance(4, true);
                } else {
                    return Cont::Fail;
                }
                Cont::Match(false)
            }
            Kind::Fenced {
                ch, len, indent, ..
            } => {
                if ln.indent < 4 && ln.peek(0) == Some(ch) && line::fence_close(ln.rest(), ch, len)
                {
                    return Cont::Closed;
                }
                for _ in 0..indent {
                    if !ln.on_space() {
                        break;
                    }
                    ln.advance(1, true);
                }
                Cont::Match(false)
            }
            Kind::Indented => {
                if ln.indent >= 4 {
                    ln.advance(4, true);
                } else if ln.blank {
                    ln.advance_to_nonspace();
                } else {
                    return Cont::Fail;
                }
                Cont::Match(false)
            }
            Kind::Html { kind } if ln.blank && kind >= 6 => Cont::Fail,
            Kind::Html { .. } => Cont::Match(false),
            Kind::Paragraph { .. } if !ln.blank => Cont::Match(false),
            // A row needs a cell: a lone `|` ends the table.
            Kind::Table { .. } if !ln.blank => {
                let rest = ln.rest();
                let cells = rest.strip_prefix('|').unwrap_or(rest);
                if cells.bytes().all(is_space) {
                    Cont::Fail
                } else {
                    Cont::Match(false)
                }
            }
            _ => Cont::Fail,
        }
    }

    pub(super) fn is_paragraph(&self, id: usize) -> bool {
        matches!(self.nodes[id].kind, Kind::Paragraph { .. })
    }

    pub(super) fn close_unmatched(
        &mut self,
        closed: &mut bool,
        matched: usize,
        ln: &Line,
        complete: bool,
    ) {
        if !*closed {
            while self.stack.len() > matched + 1 {
                self.pop_closing(ln, complete);
            }
            *closed = true;
        }
    }

    /// Close the innermost open block because `ln` does not continue it.
    fn pop_closing(&mut self, ln: &Line, complete: bool) {
        self.stack.pop();
        if self.stack.len() == 1 && complete {
            self.checkpoint(ln.start, false);
        }
    }

    /// Open a block of `kind` at `start` in the innermost block that can
    /// hold it.
    pub(super) fn add(&mut self, kind: Kind, start: usize, ln: &Line, complete: bool) -> usize {
        loop {
            let tip = &self.nodes[*self.stack.last().unwrap_or(&0)].kind;
            let fits = match tip {
                // A definition holds even one starting on its first line:
                // closing a block opened on the line would leave no line
                // start where the blocks before are final.
                Kind::Document | Kind::Quote | Kind::Item { .. } | Kind::Footnote { .. } => {
                    !matches!(kind, Kind::Item { .. })
                }
                Kind::List { .. } => matches!(kind, Kind::Item { .. }),
                _ => false,
            };
            if fits {
                break;
            }
            self.pop_closing(ln, complete);
        }
        let parent = *self.stack.last().unwrap_or(&0);
        let id = self.nodes.len();
        self.nodes
            .push(Node::new(kind, parent, start, self.line_no));
        self.nodes[parent].children.push(id);
        self.stack.push(id);
        id
    }

    pub(super) fn add_paragraph_line(&mut self, id: usize, ln: &Line) {
        let node = &mut self.nodes[id];
        if let Kind::Paragraph {
            last_line,
            last_text,
            prev_end,
            lines,
        } = &mut node.kind
        {
            *prev_end = (node.end, node.end_line);
            *last_line = ln.abs();
            *last_text = node.text.len();
            *lines += 1;
        }
        ln.push_rest(&mut node.text);
        node.text.push('\n');
    }

    /// `ln` is a delimiter row under paragraph `id`: turn the paragraph's
    /// last line into a table header.
    pub(super) fn table_head(&mut self, id: usize, ln: &Line, complete: bool) -> Option<usize> {
        let node = &self.nodes[id];
        let Kind::Paragraph {
            last_line,
            last_text,
            prev_end,
            lines,
        } = node.kind
        else {
            return None;
        };
        let header = node.text[last_text..].trim_end_matches('\n');
        // A header under paragraph text must start with `|` (after at most 3
        // spaces).
        let lead = header.bytes().take_while(|&b| b == b' ').count();
        if (lines > 1 && (lead > 3 || !header[lead..].starts_with('|'))) || !has_pipe(header) {
            return None;
        }
        let align = table::delimiter_row(ln.rest())?;
        if table::cell_count(header) != align.len() {
            return None;
        }
        let rows = vec![String::from(header.trim_start())];
        if lines == 1 {
            let node = &mut self.nodes[id];
            node.kind = Kind::Table { align, rows };
            node.text = String::new();
            return Some(id);
        }
        let header_line = node.end_line;
        let node = &mut self.nodes[id];
        node.text.truncate(last_text);
        (node.end, node.end_line) = prev_end;
        // The paragraph goes on as the table, so this is not a checkpoint.
        self.stack.pop();
        let table = self.add(Kind::Table { align, rows }, last_line, ln, complete);
        self.nodes[table].start_line = header_line;
        Some(table)
    }

    /// `id` and the blocks holding it reach this line, for list tightness.
    pub(super) fn touch_line(&mut self, mut id: usize) {
        while id != 0 {
            let node = &mut self.nodes[id];
            node.end_line = self.line_no;
            id = node.parent;
        }
    }

    /// `id` and the blocks holding it reach the end of `ln`.
    pub(super) fn extend(&mut self, mut id: usize, ln: &Line) {
        let end = ln.end();
        while id != 0 {
            let node = &mut self.nodes[id];
            node.end = end;
            node.end_line = self.line_no;
            id = node.parent;
        }
    }
}

impl Node {
    pub(super) fn new(kind: Kind, parent: usize, start: usize, line: u32) -> Self {
        Self {
            kind,
            parent,
            children: Vec::new(),
            start,
            end: start,
            start_line: line,
            end_line: line,
            text: String::new(),
        }
    }
}

fn has_pipe(row: &str) -> bool {
    let mut escaped = false;
    row.bytes().any(|b| {
        let pipe = b == b'|' && !escaped;
        escaped = b == b'\\' && !escaped;
        pipe
    })
}
