// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Shaping entry points and the run cache. A run is cached by how its
//! direction was set: one direction for all of it, a paragraph line whose
//! levels are resolved from its own text, or a line with the levels a caller
//! resolved. Whatever reads in one direction throughout is shaped and kept
//! once, as a one-direction run; a paragraph line that turns out to be one
//! is cached as a second key to that same shared run.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use super::TextRun;
use crate::bidi::{level_runs, needs_bidi, TextDirection};
use crate::cache::{key, MAX_CACHED_TEXT};
use crate::fonts::{FontId, Fonts};

/// How a cached run's direction was set; part of its cache key.
#[derive(Clone, Copy)]
enum Mode {
    /// All of it in one direction (`true`: right to left).
    Uniform(bool),
    /// A paragraph line at this base level, levels from its own text.
    Paragraph(u8),
    /// A line at this base level with the level runs a caller gave.
    Runs(u8),
}

impl Mode {
    fn code(self) -> u8 {
        match self {
            Self::Uniform(rtl) => u8::from(rtl),
            Self::Paragraph(base) => 2 + (base & 1),
            Self::Runs(base) => 4 + (base & 1),
        }
    }
}

impl Fonts {
    /// Shape one line of `text` in `font` at `px` pixels, its direction from
    /// its first strong character ([`TextDirection::Auto`]).
    pub fn shape(&self, text: &str, font: FontId, px: f32) -> TextRun {
        self.shape_spaced(text, font, px, 0.0)
    }

    /// [`shape`](Self::shape) with `letter_spacing` pixels added after every
    /// cluster.
    pub fn shape_spaced(&self, text: &str, font: FontId, px: f32, letter_spacing: f32) -> TextRun {
        TextRun::clone(&self.shape_cached(text, font, px, letter_spacing))
    }

    /// [`shape_spaced`](Self::shape_spaced) without copying: the run is shared
    /// with a bounded cache, so text drawn every frame is shaped once.
    pub fn shape_cached(
        &self,
        text: &str,
        font: FontId,
        px: f32,
        letter_spacing: f32,
    ) -> Rc<TextRun> {
        self.shape_directed(text, font, px, letter_spacing, TextDirection::Auto)
    }

    /// [`shape_cached`](Self::shape_cached) as a whole paragraph in
    /// `direction`: its level runs are shaped each in its own direction and
    /// placed in visual order (UAX #9).
    pub fn shape_directed(
        &self,
        text: &str,
        font: FontId,
        px: f32,
        letter_spacing: f32,
        direction: TextDirection,
    ) -> Rc<TextRun> {
        let base = direction.base_level(text);
        if base == 0 && !needs_bidi(text) {
            return self.shape_uniform(text, font, px, letter_spacing, false);
        }
        self.cached(
            text,
            (font, px, letter_spacing),
            (Mode::Paragraph(base), &[]),
            || {
                let mut runs = Vec::new();
                level_runs(text, base, &mut runs);
                self.shape_runs(text, (font, px, letter_spacing), base, &runs)
            },
        )
    }

    /// `text` shaped all in one direction (`rtl`: right to left) without the
    /// bidirectional algorithm: for a piece of a line whose levels the
    /// caller resolved (see [`crate::bidi::level_runs`]). Shared with the
    /// cache like [`shape_cached`](Self::shape_cached).
    pub fn shape_uniform(
        &self,
        text: &str,
        font: FontId,
        px: f32,
        letter_spacing: f32,
        rtl: bool,
    ) -> Rc<TextRun> {
        let mode = (Mode::Uniform(rtl), &[][..]);
        self.cached(text, (font, px, letter_spacing), mode, || {
            let mut glyphs = Vec::new();
            let width = self.shape_into(text, font, px, letter_spacing, rtl, &mut glyphs);
            Rc::new(TextRun {
                glyphs,
                px,
                width,
                ascent: self.ascent(font, px),
                line_height: self.line_height(font, px),
                level: u8::from(rtl),
                bidi_runs: Vec::new(),
                len: text.len(),
            })
        })
    }

    /// `text` shaped as a line at base level `base` whose level runs (in
    /// logical order, covering it) were resolved by the caller, as from
    /// [`crate::bidi::ParagraphLevels::line_runs`].
    pub(crate) fn shape_runs(
        &self,
        text: &str,
        (font, px, spacing): (FontId, f32, f32),
        base: u8,
        runs: &[(Range<usize>, u8)],
    ) -> Rc<TextRun> {
        // Levels of the base's parity only: nothing is reordered (see
        // `visual_order`), it all reads the base's way.
        if runs.iter().all(|r| r.1 & 1 == base & 1) {
            return self.shape_uniform(text, font, px, spacing, base & 1 == 1);
        }
        self.cached(text, (font, px, spacing), (Mode::Runs(base), runs), || {
            Rc::new(self.shape_bidi(text, font, px, spacing, base, runs))
        })
    }

    /// The run cached for `text` in `mode` with the caller's level runs
    /// `levels` (empty unless [`Mode::Runs`]), else `make`'s, then cached.
    /// Text longer than [`MAX_CACHED_TEXT`] is not cached.
    fn cached(
        &self,
        text: &str,
        (font, px, spacing): (FontId, f32, f32),
        (mode, levels): (Mode, &[(Range<usize>, u8)]),
        make: impl FnOnce() -> Rc<TextRun>,
    ) -> Rc<TextRun> {
        if text.len() > MAX_CACHED_TEXT {
            return make();
        }
        let hash = levels.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, (r, l)| {
            [r.end as u64, u64::from(*l)]
                .into_iter()
                .fold(h, |h, v| (h ^ v).wrapping_mul(0x100_0000_01b3))
        });
        let key = key(text, font, px, spacing, mode.code(), hash);
        if let Some(run) = self.runs.borrow_mut().get(&key, text, levels) {
            return run;
        }
        // `make` may cache the run under another key first; the borrow is
        // released meanwhile.
        let run = make();
        self.runs
            .borrow_mut()
            .insert(key, String::from(text), levels, Rc::clone(&run));
        run
    }
}
