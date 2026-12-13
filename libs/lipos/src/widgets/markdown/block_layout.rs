// SPDX-License-Identifier: MIT OR Apache-2.0
//! Block layout for `Markdown`, with reuse of unchanged blocks.
//!
//! Each block is laid out relative to its own top-left, so a block keeps its
//! layout when blocks before it change height or the document scrolls. After
//! an edit only the blocks between the unchanged head and tail are laid out
//! again; the rest are moved.

extern crate alloc;
use alloc::vec::Vec;

use super::flatten::Piece;
use super::table::TableLayout;
use crate::canvas::Bitmap;
use crate::layout::{Point, Size};
use crate::text::Fonts;
use crate::widgets::text::paragraph::{font_px, Paragraph};
use crate::widgets::text::TextSpan;

const LINE_SPACING: f32 = 4.0;
/// Code block padding: horizontal, vertical.
pub(crate) const CODE_PAD: (f32, f32) = (10.0, 8.0);
/// Indent per block quote level (its bar sits in it).
pub(crate) const QUOTE_INDENT: f32 = 14.0;
const LIST_STEP: f32 = 20.0;
/// Gap between a list marker and the item's text.
pub(crate) const MARKER_GAP: f32 = 5.0;
/// Padding around an image's alt text while it has no bitmap.
const ALT_PAD: f32 = 8.0;

/// What the widget supplies while laying out.
pub(crate) trait Hooks {
    /// A code block's spans (highlighted, cached).
    fn code(&mut self, lang: &str, text: &str) -> Vec<TextSpan>;
    /// An image source's bitmap, once loaded.
    fn image(&mut self, src: &str) -> Option<Bitmap>;
}

/// What a block draws, in block-relative coordinates.
#[derive(Clone, Debug)]
pub(crate) enum Body {
    /// Heading, paragraph, list item or quote text, `x` from the block's left.
    Text {
        x: f32,
        para: Paragraph,
    },
    /// `spans`: the code as laid out (highlighted); `content_w`: its full width.
    Code {
        para: Paragraph,
        spans: Vec<TextSpan>,
        content_w: f32,
    },
    Table(TableLayout),
    /// The bitmap once loaded; until then a box with the alt text.
    Image {
        bitmap: Option<Bitmap>,
        alt: Paragraph,
    },
    Rule,
}

/// One laid-out block: content top `y` (document-relative) and size.
#[derive(Clone, Debug)]
pub(crate) struct LaidBlock {
    pub y: f32,
    pub size: Size,
    pub body: Body,
    /// Sideways scroll of a code block or table wider than the document.
    pub scroll_x: f32,
    /// Lay out again even if the piece is unchanged (its image loaded).
    pub stale: bool,
}

impl LaidBlock {
    /// How far a code block or table can scroll sideways.
    pub(crate) fn max_scroll(&self) -> f32 {
        let content = match &self.body {
            Body::Code { content_w, .. } => *content_w,
            Body::Table(t) => t.content_w,
            _ => 0.0,
        };
        (content - self.size.w).max(0.0)
    }
}

/// Space (above, below) a block, as in the v1 renderer.
fn margins(piece: &Piece) -> (f32, f32) {
    match piece {
        Piece::Heading { .. } => (6.0, 4.0),
        Piece::Paragraph { .. } | Piece::Quote { .. } | Piece::Image { .. } => (0.0, 8.0),
        Piece::Code { .. } | Piece::Table { .. } => (0.0, 10.0),
        Piece::ListItem { .. } => (0.0, 4.0),
        Piece::Rule => (0.0, 0.0),
    }
}

/// Horizontal offset of a list item's text.
pub(crate) fn list_x(indent: u8) -> f32 {
    indent as f32 * LIST_STEP + LIST_STEP
}

/// Width of `text` in the UI font at `px`.
pub(crate) fn measure(text: &str, px: f32, fonts: &Fonts) -> f32 {
    fonts.shape(text, crate::text::FontId::UI, px).width
}

/// Size of code text for body text of `base_px`.
pub(crate) fn code_px(base_px: f32) -> f32 {
    font_px((base_px * 0.9).max(11.0), base_px)
}

fn lay_block(
    piece: &Piece,
    max_w: f32,
    px: f32,
    fonts: &Fonts,
    hooks: &mut dyn Hooks,
) -> LaidBlock {
    let text = |x: f32, spans: &[TextSpan], px: f32| {
        let para = Paragraph::new(spans, max_w - x, LINE_SPACING, px, fonts);
        (
            Size::new(para.size.w + x, para.size.h),
            Body::Text { x, para },
        )
    };
    let (size, body) = match piece {
        Piece::Heading { level, spans } => {
            let scale = [1.5, 1.3, 1.15, 1.05][(*level).clamp(1, 4) as usize - 1];
            text(0.0, spans, font_px(px * scale, px))
        }
        Piece::Paragraph { spans } => text(0.0, spans, px),
        Piece::Quote { depth, spans } => text(QUOTE_INDENT * f32::from(*depth), spans, px),
        Piece::ListItem {
            indent,
            digits,
            spans,
            ..
        } => {
            // Room left of the text for the list's widest number.
            let label: alloc::string::String = core::iter::repeat_n('0', usize::from(*digits))
                .chain(['.'])
                .collect();
            let need = if *digits > 0 {
                measure(&label, px, fonts) + MARKER_GAP
            } else {
                0.0
            };
            text(list_x(*indent) + (need - LIST_STEP).max(0.0), spans, px)
        }
        Piece::Code { lang, text } => {
            let spans = hooks.code(lang, text);
            let code_px = code_px(px);
            let para = Paragraph::new(&spans, f32::INFINITY, 0.0, code_px, fonts);
            let content_w = para.size.w + CODE_PAD.0 * 2.0;
            let w = if max_w.is_finite() { max_w } else { content_w };
            let line = fonts.line_height(crate::text::FontId::MONO, code_px);
            let h = para.size.h.max(line) + CODE_PAD.1 * 2.0;
            (
                Size::new(w, h),
                Body::Code {
                    para,
                    spans,
                    content_w,
                },
            )
        }
        Piece::Table { rows, .. } => {
            let table = TableLayout::new(rows, px, fonts);
            let size = table.size();
            (Size::new(size.w.min(max_w), size.h), Body::Table(table))
        }
        Piece::Image { src, alt } => {
            let bitmap = hooks.image(src);
            let alt_para = Paragraph::new(
                &[TextSpan::italic(alt.clone())],
                max_w - ALT_PAD * 2.0,
                LINE_SPACING,
                px,
                fonts,
            );
            let size = match &bitmap {
                Some(b) => {
                    let (w, h) = (b.width() as f32, b.height() as f32);
                    let scale = if w > max_w { max_w / w } else { 1.0 };
                    Size::new(w * scale, h * scale)
                }
                None => Size::new(
                    (alt_para.size.w + ALT_PAD * 2.0).max(120.0).min(max_w),
                    alt_para
                        .size
                        .h
                        .max(fonts.line_height(crate::text::FontId::UI, px))
                        + ALT_PAD * 2.0,
                ),
            };
            (
                size,
                Body::Image {
                    bitmap,
                    alt: alt_para,
                },
            )
        }
        Piece::Rule => (Size::new(0.0, 12.0), Body::Rule),
    };
    LaidBlock {
        y: 0.0,
        size,
        body,
        scroll_x: 0.0,
        stale: false,
    }
}

/// Lay out `new`, reusing `old_laid` for the pieces the old document and
/// `new` share at their head and tail. The old document is `new[..head]`,
/// then `old_mid`, then the last `tail` pieces of `new`. `reuse` is false
/// when the width or font changed. Returns the pieces' layout, the
/// document size and the first piece laid out again; `wraps` counts pieces
/// laid out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn relayout(
    (head, old_mid, tail): (usize, &[Piece], usize),
    old_laid: Vec<LaidBlock>,
    new: &[Piece],
    reuse: bool,
    max_w: f32,
    base_px: f32,
    fonts: &Fonts,
    hooks: &mut dyn Hooks,
    wraps: &mut u32,
) -> (Vec<LaidBlock>, Size, Option<usize>) {
    let old_len = head + old_mid.len() + tail;
    let reuse = reuse && old_laid.len() == old_len;
    let (head, tail) = if reuse {
        let new_mid = &new[head..new.len() - tail];
        let same = old_mid
            .iter()
            .zip(new_mid)
            .take_while(|(a, b)| a == b)
            .count();
        let room = old_mid.len().min(new_mid.len()) - same;
        let same_end = old_mid[same..]
            .iter()
            .rev()
            .zip(new_mid[same..].iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        (head + same, tail + same_end)
    } else {
        (0, 0)
    };
    let mut kept: Vec<Option<LaidBlock>> = old_laid.into_iter().map(Some).collect();
    let shift = old_len as isize - new.len() as isize;
    let (mut y, mut widest) = (0.0f32, 0.0f32);
    let mut laid = Vec::with_capacity(new.len());
    let mut first = None;
    for (i, block) in new.iter().enumerate() {
        let reused = if i < head {
            kept[i].take()
        } else if i >= new.len() - tail {
            kept[(i as isize + shift) as usize].take()
        } else {
            None
        };
        let mut item = reused.filter(|b| !b.stale).unwrap_or_else(|| {
            *wraps += 1;
            first.get_or_insert(i);
            let mut item = lay_block(block, max_w, base_px, fonts, hooks);
            // A block laid out again in place (the open block of a stream)
            // keeps its sideways scroll.
            let in_old_mid = i >= head && i < old_len - tail;
            if let Some(Some(old)) = kept.get(i).filter(|_| in_old_mid) {
                item.scroll_x = old.scroll_x.min(item.max_scroll());
            }
            item
        });
        let (above, below) = margins(block);
        item.y = y + above;
        y = item.y + item.size.h + below;
        widest = widest.max(item.size.w);
        laid.push(item);
    }
    (laid, Size::new(widest.min(max_w), y), first)
}

/// The link under `pos`, for a document laid out with its top-left at `origin`.
pub(crate) fn link_in<'a>(
    pieces: &'a [Piece],
    laid: &[LaidBlock],
    origin: Point,
    pos: Point,
) -> Option<&'a str> {
    pieces.iter().zip(laid).find_map(|(piece, laid)| {
        let top = Point::new(origin.x, origin.y + laid.y);
        if pos.y < top.y || pos.y >= top.y + laid.size.h {
            return None;
        }
        match (&laid.body, piece) {
            (Body::Text { x, para }, piece) => {
                let spans = match piece {
                    Piece::Heading { spans, .. }
                    | Piece::Paragraph { spans }
                    | Piece::Quote { spans, .. }
                    | Piece::ListItem { spans, .. } => spans,
                    _ => return None,
                };
                para.link_at(spans, Point::new(top.x + x, top.y), pos)
            }
            (Body::Table(table), Piece::Table { rows, align }) => {
                let inside = Point::new(pos.x - top.x + laid.scroll_x, pos.y - top.y);
                let visible = pos.x >= top.x && pos.x < top.x + laid.size.w;
                visible
                    .then(|| table.link_at(rows, align, inside))
                    .flatten()
            }
            _ => None,
        }
    })
}
