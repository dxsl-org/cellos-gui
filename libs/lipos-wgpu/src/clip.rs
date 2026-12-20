// SPDX-License-Identifier: MIT OR Apache-2.0
//! CPU-side square clip stack matching `FramebufferCanvas` truncation and
//! depth-limit semantics.

use lipos::layout::Rect;
use lipos::render::{clip_ints, CLIP_STACK_DEPTH};

/// One active clip entry.
#[derive(Clone, Copy, Debug)]
pub struct ClipEntry {
    /// Intersected float clip rectangle.
    pub rect: Rect,
    /// Whole-pixel scissor bounds `(x0, y0, x1, y1)` clamped to the surface.
    pub ints: (i32, i32, i32, i32),
}

/// Square clip stack with overflow absorption past [`CLIP_STACK_DEPTH`].
pub struct ClipStack {
    entries: Vec<ClipEntry>,
    overflow: usize,
    surface: (i32, i32),
}

impl ClipStack {
    /// A stack seeded with the full surface clip (optionally narrowed to a
    /// damage rectangle).
    pub fn new(width: u32, height: u32) -> Self {
        let (w, h) = (width as i32, height as i32);
        let full = ClipEntry {
            rect: Rect::new(0.0, 0.0, width as f32, height as f32),
            ints: (0, 0, w, h),
        };
        Self {
            entries: vec![full],
            overflow: 0,
            surface: (w, h),
        }
    }

    /// Active clip entry.
    pub fn current(&self) -> ClipEntry {
        *self
            .entries
            .last()
            .expect("the root surface clip is never popped")
    }

    /// Push `rect` intersected with the active clip. Returns `true` if pushed,
    /// `false` if absorbed due to [`CLIP_STACK_DEPTH`] overflow.
    pub fn push(&mut self, rect: Rect) -> bool {
        if self.entries.len() >= CLIP_STACK_DEPTH {
            self.overflow += 1;
            return false;
        }
        let current = self.current();
        let r = current.rect.intersect(&rect).unwrap_or(Rect::ZERO);
        let (x0, y0, x1, y1) = clip_ints(r);
        let ints = (
            x0.clamp(0, self.surface.0),
            y0.clamp(0, self.surface.1),
            x1.clamp(0, self.surface.0),
            y1.clamp(0, self.surface.1),
        );
        self.entries.push(ClipEntry { rect: r, ints });
        true
    }

    /// Pop the most recent clip. Returns `true` if an entry was popped,
    /// `false` if an overflow push was absorbed or only the root clip remains.
    pub fn pop(&mut self) -> bool {
        if self.overflow > 0 {
            self.overflow -= 1;
            return false;
        }
        if self.entries.len() <= 1 {
            return false;
        }
        self.entries.pop();
        true
    }
}
