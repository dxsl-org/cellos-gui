// SPDX-License-Identifier: MIT OR Apache-2.0
//! The widget's document state: flattened pieces, their layout, and the
//! caches of the app's hooks (highlighted code, image values).

extern crate alloc;
use alloc::{collections::BTreeMap, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};
use core::hash::{Hash, Hasher};

use super::block_layout::{relayout, Body, Hooks, LaidBlock};
use super::code::{code_spans, Highlighter};
use super::flatten::{flatten, Piece};
use super::parse::IncrementalDoc;
use crate::canvas::Bitmap;
use crate::layout::Size;
use crate::signal::{Signal, SubscriptionHandle};
use crate::text::Fonts;
use crate::value::Value;
use crate::widgets::text::TextSpan;

/// Most highlighted code blocks kept; past it the cache starts over.
const MAX_HIGHLIGHTS: usize = 256;

/// Maps an image source to its bitmap, `None` until loaded.
pub(crate) type ImageResolver = Rc<dyn Fn(&str) -> Value<Option<Bitmap>>>;

/// An image source's value and the subscription that lays its block out
/// again when it loads.
struct ImageEntry {
    value: Value<Option<Bitmap>>,
    _watch: Option<SubscriptionHandle>,
}

/// Flattened blocks, their layout and what it was made for.
#[derive(Default)]
pub(crate) struct Doc {
    pub pieces: Vec<Piece>,
    /// Index of the first piece of each top-level block.
    pub(super) starts: Vec<usize>,
    /// `IncrementalDoc::generation` the pieces were flattened from.
    pub(super) seen: u64,
    pub laid: Vec<LaidBlock>,
    pub width: f32,
    pub px: f32,
    /// The app's text changed since it was copied into the source.
    pub stale: bool,
    pub size: Size,
    /// Pieces laid out so far (tests count re-layouts).
    pub wraps: u32,
    pub hooks: HookState,
    /// Top of the first block the last update laid out again (document
    /// coordinates): what changed is below it.
    pub changed_from: Option<f32>,
}

/// The app's hooks and what they returned.
#[derive(Default)]
pub(crate) struct HookState {
    pub highlighter: Option<Highlighter>,
    /// Highlighter calls so far (tests).
    pub highlights_run: u32,
    highlights: BTreeMap<u64, Vec<TextSpan>>,
    pub resolver: Option<ImageResolver>,
    images: BTreeMap<String, ImageEntry>,
    /// Called when an image loads; set once the widget is in a tree.
    wake: Option<Rc<dyn Fn()>>,
    /// An image loaded since the last layout. A cell, not a `Doc` field:
    /// a resolver may load synchronously while the document is borrowed.
    pub loaded: Rc<Cell<bool>>,
}

impl Doc {
    /// Bring the layout up to date with `source` (first copying `text` into
    /// it if that changed) at `(width, px)`.
    pub(crate) fn update(
        &mut self,
        source: &RefCell<IncrementalDoc>,
        text: Option<&Signal<String>>,
        width: f32,
        px: f32,
        fonts: &Fonts,
    ) {
        let mut source = source.borrow_mut();
        if core::mem::take(&mut self.stale) {
            if let Some(text) = text {
                source.set(&text.get());
            }
        }
        source.update();
        let generation = source.generation();
        let same_key = self.width == width && self.px == px;
        let images = self.hooks.loaded.take() && self.mark_loaded_images();
        self.changed_from = None;
        if generation == self.seen && same_key && !images {
            return;
        }
        // Top-level blocks `from..old_end` became `from..new_end`; after one
        // missed update every block is flattened again.
        let blocks = source.blocks();
        let (from, new_end, old_end) = if generation == self.seen {
            let n = self.starts.len();
            (n, n, n)
        } else if generation == self.seen + 1 {
            let changed = source.changed();
            (
                changed.start,
                changed.end,
                changed.start + source.replaced(),
            )
        } else {
            (0, blocks.len(), self.starts.len())
        };
        let piece = |i: usize| self.starts.get(i).copied().unwrap_or(self.pieces.len());
        let (piece_from, piece_end) = (piece(from), piece(old_end));
        let (mut mid, mut mid_starts) = (Vec::new(), Vec::new());
        flatten(&blocks[from..new_end], &mut mid, &mut mid_starts);
        let grown = mid.len() as isize - (piece_end - piece_from) as isize;
        let new_mid = mid.len();
        let old_mid: Vec<Piece> = self.pieces.splice(piece_from..piece_end, mid).collect();
        let rest: Vec<usize> = self.starts.drain(old_end..).collect();
        self.starts.truncate(from);
        self.starts
            .extend(mid_starts.into_iter().map(|s| s + piece_from));
        self.starts
            .extend(rest.into_iter().map(|s| (s as isize + grown) as usize));
        let tail = self.pieces.len() - piece_from - new_mid;
        let laid = core::mem::take(&mut self.laid);
        let pieces = core::mem::take(&mut self.pieces);
        let mut wraps = self.wraps;
        let (laid, size, first) = relayout(
            (piece_from, &old_mid, tail),
            laid,
            &pieces,
            same_key,
            width,
            px,
            fonts,
            &mut self.hooks,
            &mut wraps,
        );
        self.pieces = pieces;
        if self
            .hooks
            .forget(&old_mid, &self.pieces[piece_from..piece_from + new_mid])
        {
            let pieces = &self.pieces;
            let live = |src: &str| {
                pieces
                    .iter()
                    .any(|p| matches!(p, Piece::Image { src: s, .. } if s == src))
            };
            self.hooks.images.retain(|src, _| live(src));
        }
        // From the previous block's bottom: the gap above a block changes too.
        self.changed_from = first.map(|i| match i.checked_sub(1).and_then(|p| laid.get(p)) {
            Some(above) => above.y + above.size.h,
            None => 0.0,
        });
        (self.laid, self.size, self.seen, self.wraps) = (laid, size, generation, wraps);
        (self.width, self.px) = (width, px);
    }

    /// Marks image blocks whose bitmap changed; true if any did.
    fn mark_loaded_images(&mut self) -> bool {
        let mut any = false;
        for (piece, laid) in self.pieces.iter().zip(&mut self.laid) {
            if let (Piece::Image { src, .. }, Body::Image { bitmap, .. }) = (piece, &laid.body) {
                let now = self
                    .hooks
                    .images
                    .get(src.as_str())
                    .and_then(|e| e.value.get().clone());
                if now != *bitmap {
                    laid.stale = true;
                    any = true;
                }
            }
        }
        any
    }
}

impl Hooks for HookState {
    /// Highlighted once per distinct block.
    fn code(&mut self, lang: &str, text: &str) -> Vec<TextSpan> {
        let Some(highlighter) = &self.highlighter else {
            return code_spans(lang, text, None);
        };
        let key = hash(lang, text);
        if let Some(spans) = self.highlights.get(&key) {
            return spans.clone();
        }
        self.highlights_run += 1;
        let spans = code_spans(lang, text, Some(highlighter));
        if self.highlights.len() >= MAX_HIGHLIGHTS {
            self.highlights.clear();
        }
        self.highlights.insert(key, spans.clone());
        spans
    }

    /// Asks the resolver the first time a source is seen.
    fn image(&mut self, src: &str) -> Option<Bitmap> {
        let resolver = self.resolver.as_ref()?;
        if !self.images.contains_key(src) {
            let value = resolver(src);
            let watch = self
                .wake
                .clone()
                .map(|wake| value.subscribe(move || wake()));
            self.images.insert(
                String::from(src),
                ImageEntry {
                    value,
                    _watch: watch,
                },
            );
        }
        self.images[src].value.get().clone()
    }
}

impl HookState {
    /// Drops what the hooks returned for `replaced` pieces that `kept` does
    /// not have again (the partial versions of a streamed code block); true
    /// if an image went, so the caller drops images no longer shown.
    fn forget(&mut self, replaced: &[Piece], kept: &[Piece]) -> bool {
        let mut images = false;
        for piece in replaced.iter().filter(|p| !kept.contains(p)) {
            match piece {
                Piece::Code { lang, text } => {
                    self.highlights.remove(&hash(lang, text));
                }
                Piece::Image { .. } => images = true,
                _ => {}
            }
        }
        images
    }

    /// Subscribes every known image to `wake` (the widget joined a tree).
    pub(crate) fn watch_images(&mut self, wake: Rc<dyn Fn()>) {
        for entry in self.images.values_mut() {
            let wake = wake.clone();
            entry._watch = Some(entry.value.subscribe(move || wake()));
        }
        self.wake = Some(wake);
    }
}

/// FNV-1a style 64-bit hash of a code block (no_std, deterministic).
fn hash(lang: &str, text: &str) -> u64 {
    struct Fnv(u64);
    impl Hasher for Fnv {
        fn finish(&self) -> u64 {
            self.0
        }
        fn write(&mut self, bytes: &[u8]) {
            for b in bytes {
                self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    (lang, text).hash(&mut h);
    h.finish()
}
