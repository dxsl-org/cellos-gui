// SPDX-License-Identifier: MIT OR Apache-2.0
//! The one surface contract Lipos draws into: a CPU pixel buffer plus damage.
//!
//! Every platform supplies a [`PixelTarget`] (a Cellos compositor surface, a
//! desktop window buffer, an off-screen buffer); renderers and the
//! `surface::*` helpers draw only through it.

extern crate alloc;
use alloc::{vec, vec::Vec};

/// Byte layout of one pixel in [`PixelTarget::pixels_mut`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PixelFormat {
    /// B, G, R, A at ascending addresses; 4 bytes per pixel.
    Bgra8888,
}

impl PixelFormat {
    /// Bytes per pixel.
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Bgra8888 => 4,
        }
    }
}

/// A target-local rectangle in whole pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    /// Left edge, pixels.
    pub x: i32,
    /// Top edge, pixels.
    pub y: i32,
    /// Width, pixels.
    pub w: u32,
    /// Height, pixels.
    pub h: u32,
}

/// A CPU-writable pixel buffer that reports what changed.
///
/// Contract: `pixels_mut().len()` is at least `stride() * height` and `stride()`
/// is at least `width * format().bytes_per_pixel()`. Drawing code still clamps
/// to the slice it gets, so a target that breaks this loses pixels, never
/// memory safety.
pub trait PixelTarget {
    /// `(width, height)` in pixels.
    fn size(&self) -> (u32, u32);
    /// Bytes between the starts of two rows.
    fn stride(&self) -> usize;
    /// Pixel layout of `pixels_mut()`; BGRA8888 unless overridden.
    fn format(&self) -> PixelFormat {
        PixelFormat::Bgra8888
    }
    /// Raw pixel bytes, `stride()` bytes per row.
    fn pixels_mut(&mut self) -> &mut [u8];
    /// Mark `rect` (already clipped to the target) for presentation.
    fn damage(&mut self, rect: PixelRect);
    /// Mark the whole target for presentation.
    fn damage_all(&mut self) {
        let (w, h) = self.size();
        self.damage(PixelRect { x: 0, y: 0, w, h });
    }
}

/// Packed BGRA8888 buffer owned in memory: the headless and test target.
///
/// Damage accumulates until [`BufferTarget::take_damage`] (its bounding box)
/// or [`BufferTarget::take_damage_rects`] (the rectangles, at most eight).
pub struct BufferTarget {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    damage: Option<PixelRect>,
    rects: Vec<PixelRect>,
}

/// Damaged rectangles kept apart; past it they become their bounding box.
const MAX_DAMAGE_RECTS: usize = 8;

impl BufferTarget {
    /// A zero-filled `width × height` buffer; a zero side clips every draw.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            pixels: vec![0; width as usize * height as usize * 4],
            width,
            height,
            damage: None,
            rects: Vec::new(),
        }
    }

    /// Packed BGRA8888 bytes, `width * 4` bytes per row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Bounding box of everything damaged since the last call (either
    /// `take_` call).
    pub fn take_damage(&mut self) -> Option<PixelRect> {
        self.rects.clear();
        self.damage.take()
    }

    /// The rectangles damaged since the last call (either `take_` call),
    /// for a presenter that copies only them.
    pub fn take_damage_rects(&mut self) -> Vec<PixelRect> {
        self.damage = None;
        core::mem::take(&mut self.rects)
    }
}

impl PixelTarget for BufferTarget {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn stride(&self) -> usize {
        self.width as usize * 4
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    fn damage(&mut self, rect: PixelRect) {
        let bbox = match self.damage {
            None => rect,
            Some(old) => union(old, rect),
        };
        self.damage = Some(bbox);
        if self.rects.len() < MAX_DAMAGE_RECTS {
            self.rects.push(rect);
        } else {
            self.rects.clear();
            self.rects.push(bbox);
        }
    }
}

fn union(a: PixelRect, b: PixelRect) -> PixelRect {
    let right = (i64::from(a.x) + i64::from(a.w)).max(i64::from(b.x) + i64::from(b.w));
    let bottom = (i64::from(a.y) + i64::from(a.h)).max(i64::from(b.y) + i64::from(b.h));
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    PixelRect {
        x,
        y,
        w: (right - i64::from(x)) as u32,
        h: (bottom - i64::from(y)) as u32,
    }
}
