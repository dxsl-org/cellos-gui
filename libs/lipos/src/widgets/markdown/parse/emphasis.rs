// SPDX-License-Identifier: MIT OR Apache-2.0
//! Emphasis resolution (CommonMark "process emphasis") and the final
//! pieces → spans pass.
//!
//! Simplifications, documented: `~`/`~~` strike when opener and closer have
//! the same length (one or two), as in GFM; a run of three or more `~` is
//! text. Emphasis inside an image's alt text is dropped (the alt is plain).

extern crate alloc;
use alloc::{string::String, vec::Vec};

use super::inline::Piece;
use crate::widgets::text::TextSpan;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Style {
    Em,
    Strong,
    Strike,
}

/// One delimiter run in the list: its piece and neighbours.
struct Node {
    piece: usize,
    prev: Option<usize>,
    next: Option<usize>,
}

/// The delimiter runs not yet resolved, as a linked list over piece indices.
#[derive(Default)]
pub(super) struct Delims {
    nodes: Vec<Node>,
    head: Option<usize>,
    tail: Option<usize>,
}

impl Delims {
    pub fn push(&mut self, piece: usize) {
        let id = self.nodes.len();
        self.nodes.push(Node {
            piece,
            prev: self.tail,
            next: None,
        });
        match self.tail {
            Some(t) => self.nodes[t].next = Some(id),
            None => self.head = Some(id),
        }
        self.tail = Some(id);
    }

    pub fn tail(&self) -> Option<usize> {
        self.tail
    }

    fn remove(&mut self, id: usize) {
        let Node { prev, next, .. } = self.nodes[id];
        match prev {
            Some(p) => self.nodes[p].next = next,
            None => self.head = next,
        }
        match next {
            Some(n) => self.nodes[n].prev = prev,
            None => self.tail = prev,
        }
    }

    /// Match the runs after `bottom`, then drop them from the list.
    pub fn process(&mut self, pieces: &mut [Piece], bottom: Option<usize>) {
        // Per (character, closer can open, closer length % 3): where the
        // last failed search for an opener stopped.
        let mut openers_bottom = [[bottom; 3]; 6];
        let mut closer = match bottom {
            Some(b) => self.nodes[b].next,
            None => self.head,
        };
        let delim = |pieces: &[Piece], nodes: &[Node], id: usize| match &pieces[nodes[id].piece] {
            Piece::Delim(d) => (d.ch, d.count, d.orig, d.can_open, d.can_close),
            _ => unreachable!("delimiter list holds delimiter pieces"),
        };
        while let Some(c) = closer {
            let (ch, count, orig, c_open, c_close) = delim(pieces, &self.nodes, c);
            if !c_close {
                closer = self.nodes[c].next;
                continue;
            }
            let slot = usize::from(c_open) + 2 * (ch == b'_') as usize + 4 * (ch == b'~') as usize;
            let floor = openers_bottom[slot][orig % 3];
            let mut opener = self.nodes[c].prev;
            let mut found = None;
            while let Some(o) = opener.filter(|&o| Some(o) > floor) {
                let (och, ocount, oorig, o_open, o_close) = delim(pieces, &self.nodes, o);
                let odd = (o_close || c_open) && orig % 3 != 0 && (oorig + orig) % 3 == 0;
                let fits = if ch == b'~' { ocount == count } else { !odd };
                if och == ch && o_open && fits {
                    found = Some((o, ocount));
                    break;
                }
                opener = self.nodes[o].prev;
            }
            let Some((o, ocount)) = found else {
                openers_bottom[slot][orig % 3] = self.nodes[c].prev;
                let next = self.nodes[c].next;
                if !c_open {
                    self.remove(c);
                }
                closer = next;
                continue;
            };
            let used = if ch == b'~' {
                count
            } else if count >= 2 && ocount >= 2 {
                2
            } else {
                1
            };
            let style = match (ch, used) {
                (b'~', _) => Style::Strike,
                (_, 2) => Style::Strong,
                _ => Style::Em,
            };
            if let Piece::Delim(d) = &mut pieces[self.nodes[o].piece] {
                d.count -= used;
                d.opens[style as usize] += 1;
            }
            if let Piece::Delim(d) = &mut pieces[self.nodes[c].piece] {
                d.count -= used;
                d.closes[style as usize] += 1;
            }
            // Runs between the pair can no longer match.
            self.nodes[o].next = Some(c);
            self.nodes[c].prev = Some(o);
            if ocount == used {
                self.remove(o);
            }
            if count == used {
                closer = self.nodes[c].next;
                self.remove(c);
            }
        }
        match bottom {
            Some(b) => {
                self.nodes[b].next = None;
                self.tail = Some(b);
            }
            None => (self.head, self.tail) = (None, None),
        }
    }
}

#[derive(Default)]
struct Spans {
    out: Vec<TextSpan>,
    em: u32,
    strong: u32,
    strike: u32,
    links: Vec<String>,
}

impl Spans {
    fn styled(&self, text: String, code: bool) -> TextSpan {
        let mut span = TextSpan::plain(text);
        span.bold = self.strong > 0;
        span.italic = self.em > 0;
        span.strike = self.strike > 0;
        span.code = code;
        span.link = self.links.last().cloned();
        span
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let span = self.styled(String::new(), false);
        if let Some(last) = self.out.last_mut() {
            let same = !last.code
                && !last.superscript
                && last.image.is_none()
                && (last.bold, last.italic, last.strike) == (span.bold, span.italic, span.strike)
                && last.link == span.link;
            if same {
                last.text.push_str(text);
                return;
            }
        }
        self.out.push(TextSpan {
            text: String::from(text),
            ..span
        });
    }

    /// Close `closes`, then open `opens` (counts per `Style`).
    fn restyle(&mut self, closes: [u32; 3], opens: [u32; 3]) {
        for (counter, (close, open)) in [&mut self.em, &mut self.strong, &mut self.strike]
            .into_iter()
            .zip(closes.into_iter().zip(opens))
        {
            *counter = counter.saturating_sub(close) + open;
        }
    }
}

/// Resolved pieces → spans; text comes from `arena`.
pub(super) fn render(pieces: Vec<Piece>, arena: &str) -> Vec<TextSpan> {
    let mut spans = Spans {
        out: Vec::with_capacity(pieces.len() / 2 + 1),
        ..Spans::default()
    };
    // Open links and images, innermost last: `true` for an image.
    let mut open: Vec<bool> = Vec::new();
    // The image whose alt text is being collected, and its nesting depth.
    let mut image: Option<(String, String, usize)> = None;
    for piece in pieces {
        if let Some((_, alt, depth)) = &mut image {
            match piece {
                Piece::Text(t) | Piece::Code(t) => alt.push_str(&arena[t]),
                Piece::Delim(d) => alt.extend(core::iter::repeat_n(d.ch as char, d.count)),
                Piece::Bracket { image } => alt.push_str(if image { "![" } else { "[" }),
                Piece::Footnote { text, .. } => alt.push_str(&text),
                Piece::LinkStart { .. } => *depth += 1,
                Piece::LinkEnd => {
                    *depth -= 1;
                    if *depth == 0 {
                        let (src, alt, _) = image.take().expect("collecting an image");
                        let mut span = spans.styled(alt, false);
                        span.image = Some(src);
                        spans.out.push(span);
                        open.pop();
                    }
                }
            }
            continue;
        }
        match piece {
            Piece::Text(t) => spans.text(&arena[t]),
            Piece::Code(t) => {
                if !t.is_empty() {
                    let span = spans.styled(String::from(&arena[t]), true);
                    spans.out.push(span);
                }
            }
            Piece::Delim(d) => {
                spans.restyle(d.closes, [0; 3]);
                if d.count > 0 {
                    let run: String = core::iter::repeat_n(d.ch as char, d.count).collect();
                    spans.text(&run);
                }
                spans.restyle([0; 3], d.opens);
            }
            Piece::Bracket { image } => spans.text(if image { "![" } else { "[" }),
            Piece::Footnote { label, text } => {
                let mut span = spans.styled(text, false);
                span.superscript = true;
                span.link = Some(alloc::format!("#fn-{label}"));
                spans.out.push(span);
            }
            Piece::LinkStart { url, image: true } => {
                image = Some((url, String::new(), 1));
                open.push(true);
            }
            Piece::LinkStart { url, image: false } => {
                spans.links.push(url);
                open.push(false);
            }
            Piece::LinkEnd => {
                if open.pop() == Some(false) {
                    spans.links.pop();
                }
            }
        }
    }
    spans.out
}
