// SPDX-License-Identifier: MIT OR Apache-2.0
//! The widget's document state: flattened pieces, their layout, and the
//! caches of the app's hooks (highlighted code, image values).

extern crate alloc;
use alloc::{collections::BTreeMap, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use core::hash::{Hash, Hasher};

use super::block_layout::{Body, Hooks, LaidBlock};
use super::code::{code_spans, Highlighter};
use super::flatten::{Footnotes, Piece};
use crate::canvas::Bitmap;
use crate::layout::Size;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::text::TextSpan;

mod update;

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
    /// The top-level blocks' pieces, then the footnote section's.
    pub pieces: Vec<Piece>,
    /// Index of the first piece of each top-level block.
    pub(super) starts: Vec<usize>,
    pub(super) footnotes: Footnotes,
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
