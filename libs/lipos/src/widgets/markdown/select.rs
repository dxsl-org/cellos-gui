// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown as selectable text: the text of its blocks (table cells too) in
//! order, cells of a row joined by `\t`, everything else by `\n`. Markers,
//! images and rules are not text.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Range;

use super::block_layout::{Body, CODE_PAD};
use super::doc::Doc;
use super::flatten::Piece;
use super::parse::ColumnAlign;
use super::view::Markdown;
use crate::layout::{Point, Rect};
use crate::widgets::text::paragraph::Paragraph;
use crate::widgets::text::{SelectableText, TextSpan};

/// One paragraph of the document's text.
struct Segment<'a> {
    para: &'a Paragraph,
    spans: &'a [TextSpan],
    /// Top-left of the paragraph, document-relative (scroll applied).
    origin: Point,
    /// What the block clips its text to, document-relative.
    clip: Rect,
    /// First text position; `len` bytes follow, then one separator byte.
    start: usize,
    len: usize,
    /// The separator before it is a tab (the next cell of a table row).
    tab: bool,
    piece: usize,
}

impl Segment<'_> {
    fn range(&self) -> Range<usize> {
        self.start..self.start + self.len
    }
}

fn segments<'a>(doc: &'a Doc) -> Vec<Segment<'a>> {
    let mut out: Vec<Segment<'a>> = Vec::new();
    let mut at = 0;
    for (piece, (p, laid)) in doc.pieces.iter().zip(&doc.laid).enumerate() {
        let clip = Rect::new(0.0, laid.y, laid.size.w, laid.size.h);
        let mut add = |para: &'a Paragraph, spans: &'a [TextSpan], x: f32, y: f32, tab: bool| {
            let len = para.text_len(spans);
            let start = if out.is_empty() { 0 } else { at + 1 };
            let origin = Point::new(x, laid.y + y);
            out.push(Segment {
                para,
                spans,
                origin,
                clip,
                start,
                len,
                tab,
                piece,
            });
            at = start + len;
        };
        match (&laid.body, p) {
            (
                Body::Text { x, para },
                Piece::Heading { spans, .. }
                | Piece::Paragraph { spans }
                | Piece::Quote { spans, .. }
                | Piece::ListItem { spans, .. },
            ) => add(para, spans, *x, 0.0, false),
            (Body::Code { para, spans, .. }, _) => {
                add(para, spans, CODE_PAD.0 - laid.scroll_x, CODE_PAD.1, false);
            }
            (Body::Table(table), Piece::Table { rows, align }) => {
                for (r, row) in table.cells.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        let spans = rows[r].get(c).map_or(&[][..], Vec::as_slice);
                        let a = align.get(c).copied().unwrap_or(ColumnAlign::None);
                        let o = table.cell_origin(r, c, a);
                        add(cell, spans, o.x - laid.scroll_x, o.y, c > 0);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

impl Markdown {
    fn doc_point(&self, p: Point) -> Point {
        Point::new(p.x - self.bounds.x, p.y - self.bounds.y)
    }
}

impl SelectableText for Markdown {
    fn text_len(&self) -> usize {
        let doc = self.doc.borrow();
        segments(&doc).last().map_or(0, |s| s.start + s.len)
    }

    fn text_bounds(&self) -> Rect {
        self.bounds
    }

    fn hit(&self, p: Point) -> usize {
        let doc = self.doc.borrow();
        let q = self.doc_point(p);
        let segs = segments(&doc);
        // The lowest row of paragraphs starting at or above the point; in a
        // row (table cells), the cell under it or the last one left of it.
        let top = segs
            .iter()
            .filter(|s| s.origin.y <= q.y)
            .map(|s| s.origin.y)
            .fold(None, |m: Option<f32>, y| Some(m.map_or(y, |m| m.max(y))));
        let Some(top) = top else {
            return 0;
        };
        let row = segs.iter().filter(|s| s.origin.y == top);
        let seg = row
            .clone()
            .rfind(|s| s.origin.x <= q.x)
            .or_else(|| row.clone().next());
        let Some(seg) = seg else {
            return 0;
        };
        let local = Point::new(q.x - seg.origin.x, q.y - seg.origin.y);
        seg.start + seg.para.hit(local).min(seg.len)
    }

    fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>) {
        let doc = self.doc.borrow();
        let o = self.bounds.origin();
        let mut boxes = Vec::new();
        for seg in segments(&doc) {
            let r = seg.range();
            let (from, to) = (range.start.max(r.start), range.end.min(r.end));
            if from >= to {
                continue;
            }
            boxes.clear();
            seg.para
                .selection_rects(from - seg.start..to - seg.start, &mut boxes);
            for b in &boxes {
                let b = b.offset(seg.origin.x, seg.origin.y);
                if let Some(b) = b.intersect(&seg.clip) {
                    out.push(b.offset(o.x, o.y));
                }
            }
        }
    }

    fn text_in(&self, range: Range<usize>) -> String {
        let doc = self.doc.borrow();
        let mut out = String::new();
        for seg in segments(&doc) {
            if seg.start > range.start && seg.start <= range.end && seg.start > 0 {
                out.push(if seg.tab { '\t' } else { '\n' });
            }
            let r = seg.range();
            let (from, to) = (range.start.max(r.start), range.end.min(r.end));
            if from < to {
                out.push_str(
                    &seg.para
                        .text_in(seg.spans, from - seg.start..to - seg.start),
                );
            }
        }
        out
    }

    fn source_in(&self, range: Range<usize>) -> Option<String> {
        let doc = self.doc.borrow();
        let segs = segments(&doc);
        let touched = |s: &&Segment<'_>| s.start <= range.end && s.start + s.len >= range.start;
        let source = self.source.doc().borrow();
        let blocks = source.blocks();
        // A note's pieces come from its definition, wherever it is written.
        let body_end = doc.pieces.len() - doc.footnotes.pieces();
        let source_of = |piece: usize| {
            let block = if piece < body_end {
                blocks.get(doc.starts.partition_point(|&s| s <= piece).checked_sub(1)?)?
            } else {
                let (top, path) = doc.footnotes.note_at(piece - body_end)?;
                let top = blocks.get(top)?;
                path.iter().try_fold(top, |b, &c| b.children.get(c))?
            };
            Some(block.source.clone())
        };
        // The notes come after the text but not in the source: cover all.
        let span = segs
            .iter()
            .filter(touched)
            .map(|s| source_of(s.piece))
            .try_fold(None, |span: Option<Range<usize>>, r| {
                let r = r?;
                Some(Some(match span {
                    Some(s) => s.start.min(r.start)..s.end.max(r.end),
                    None => r,
                }))
            })??;
        source.source().get(span).map(String::from)
    }

    fn block_at(&self, pos: usize) -> Range<usize> {
        let doc = self.doc.borrow();
        let segs = segments(&doc);
        segs.iter()
            .find(|s| pos <= s.start + s.len)
            .map_or(pos..pos, Segment::range)
    }
}
