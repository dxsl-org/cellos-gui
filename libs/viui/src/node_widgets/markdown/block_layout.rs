// SPDX-License-Identifier: MIT
//! Block layout for `Markdown`, with reuse of unchanged blocks.
//!
//! Each block is laid out relative to its own top-left, so a block keeps its
//! layout when blocks before it change height or the document scrolls. After
//! an edit only the blocks between the unchanged head and tail are laid out
//! again; the rest are moved.

extern crate alloc;
use alloc::vec::Vec;

use super::parse::MarkdownBlock;
use crate::font_context::FontContext;
use crate::layout::{Point, Size};
use crate::node_widgets::text::link_at;
use crate::node_widgets::text::wrap::{font_px, wrap, Wrapped};
use crate::node_widgets::text::TextSpan;

const LINE_SPACING: f32 = 4.0;
/// Code block padding: horizontal, vertical.
pub(crate) const CODE_PAD: (f32, f32) = (10.0, 8.0);
const QUOTE_INDENT: f32 = 14.0;
const LIST_STEP: f32 = 16.0;

/// What a block draws, in block-relative coordinates.
#[derive(Clone, Debug)]
pub(crate) enum Body {
    Heading {
        size_px: f32,
    },
    /// Paragraph, list item or quote text, `x` from the block's left.
    Words {
        x: f32,
        wrapped: Wrapped,
    },
    Code {
        size_px: f32,
        line_h: f32,
    },
    Rule,
}

/// One laid-out block: content top `y` (document-relative) and size.
#[derive(Clone, Debug)]
pub(crate) struct LaidBlock {
    pub y: f32,
    pub size: Size,
    pub body: Body,
}

/// Space (above, below) a block, as in the v1 renderer.
fn margins(block: &MarkdownBlock) -> (f32, f32) {
    match block {
        MarkdownBlock::Heading { .. } => (6.0, 4.0),
        MarkdownBlock::Paragraph { .. } | MarkdownBlock::Blockquote { .. } => (0.0, 8.0),
        MarkdownBlock::CodeBlock { .. } => (0.0, 10.0),
        MarkdownBlock::ListItem { .. } => (0.0, 4.0),
        MarkdownBlock::Rule => (0.0, 0.0),
    }
}

/// Horizontal offset of a list item's text.
pub(crate) fn list_x(indent: u8) -> f32 {
    indent as f32 * LIST_STEP + LIST_STEP
}

fn lay_block(block: &MarkdownBlock, max_w: f32, base_px: f32, font: &mut FontContext) -> LaidBlock {
    let words = |x: f32, spans: &[TextSpan], font: &mut FontContext| {
        let wrapped = wrap(spans, max_w - x, LINE_SPACING, base_px, font);
        let size = Size::new(wrapped.size.w + x, wrapped.size.h);
        (size, Body::Words { x, wrapped })
    };
    let (size, body) = match block {
        MarkdownBlock::Heading { level, text } => {
            let scale = [1.5, 1.3, 1.15, 1.05][(*level).clamp(1, 4) as usize - 1];
            let size_px = font_px(base_px * scale, base_px);
            let w = font.atlas.measure(text, size_px);
            (
                Size::new(w, font.atlas.line_height(size_px)),
                Body::Heading { size_px },
            )
        }
        MarkdownBlock::Paragraph { spans } => words(0.0, spans, font),
        MarkdownBlock::Blockquote { spans } => words(QUOTE_INDENT, spans, font),
        MarkdownBlock::ListItem { indent, spans, .. } => words(list_x(*indent), spans, font),
        MarkdownBlock::CodeBlock { lines, .. } => {
            let size_px = font_px((base_px * 0.9).max(11.0), base_px);
            let line_h = font.atlas.line_height(size_px);
            let w = if max_w.is_finite() {
                max_w
            } else {
                let widest = lines.iter().map(|l| font.atlas.measure(l, size_px));
                widest.fold(0.0, f32::max) + CODE_PAD.0 * 2.0
            };
            let h = lines.len() as f32 * line_h + CODE_PAD.1 * 2.0;
            (Size::new(w, h), Body::Code { size_px, line_h })
        }
        MarkdownBlock::Rule => (Size::new(0.0, 12.0), Body::Rule),
    };
    LaidBlock { y: 0.0, size, body }
}

/// Lay out `new`, reusing `old_laid` for the blocks of `old` that `new` keeps
/// at its head and tail. `reuse` is false when the width or font changed.
/// Returns the blocks and the document size; `wraps` counts blocks laid out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn relayout(
    old: &[MarkdownBlock],
    old_laid: Vec<LaidBlock>,
    new: &[MarkdownBlock],
    reuse: bool,
    max_w: f32,
    base_px: f32,
    font: &mut FontContext,
    wraps: &mut u32,
) -> (Vec<LaidBlock>, Size) {
    let reuse = reuse && old_laid.len() == old.len();
    let head = if reuse {
        old.iter().zip(new).take_while(|(a, b)| a == b).count()
    } else {
        0
    };
    let room = old.len().min(new.len()) - head;
    let tail = if reuse {
        old.iter()
            .rev()
            .zip(new.iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count()
    } else {
        0
    };
    let mut kept: Vec<Option<LaidBlock>> = old_laid.into_iter().map(Some).collect();
    let shift = old.len() as isize - new.len() as isize;
    let (mut y, mut widest) = (0.0f32, 0.0f32);
    let mut laid = Vec::with_capacity(new.len());
    for (i, block) in new.iter().enumerate() {
        let reused = if i < head {
            kept[i].take()
        } else if i >= new.len() - tail {
            kept[(i as isize + shift) as usize].take()
        } else {
            None
        };
        let mut item = reused.unwrap_or_else(|| {
            *wraps += 1;
            lay_block(block, max_w, base_px, font)
        });
        let (above, below) = margins(block);
        item.y = y + above;
        y = item.y + item.size.h + below;
        widest = widest.max(item.size.w);
        laid.push(item);
    }
    (laid, Size::new(widest.min(max_w), y))
}

/// The link under `pos`, for a document laid out with its top-left at `origin`.
pub(crate) fn link_in<'a>(
    blocks: &'a [MarkdownBlock],
    laid: &[LaidBlock],
    origin: Point,
    pos: Point,
) -> Option<&'a str> {
    blocks.iter().zip(laid).find_map(|(block, laid)| {
        let Body::Words { x, wrapped } = &laid.body else {
            return None;
        };
        let spans = match block {
            MarkdownBlock::Paragraph { spans }
            | MarkdownBlock::Blockquote { spans }
            | MarkdownBlock::ListItem { spans, .. } => spans,
            _ => return None,
        };
        let at = Point::new(origin.x + x, origin.y + laid.y);
        link_at(&wrapped.words, spans, at, pos)
    })
}
