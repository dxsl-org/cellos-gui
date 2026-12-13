// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`MipCache`]: halved copies of bitmaps drawn much smaller than they are.
//!
//! Shrinking samples at most four source pixels per axis, so past 2× it
//! skips pixels and shimmers. Drawn at a half or less, a bitmap is drawn from
//! its largest halving (box filtered, alpha weighted) still at least as large
//! as the drawing, then filtered the rest of the way.

extern crate alloc;
use alloc::{collections::BTreeMap, vec::Vec};

use super::Bitmap;

/// Default memory for the halvings, bytes.
const DEFAULT_BUDGET: usize = 64 << 20;

/// The halvings of one bitmap (by id), `levels[0]` half its size.
struct Entry {
    /// The bitmap version the first `valid` levels were made from.
    version: u64,
    valid: usize,
    levels: Vec<Bitmap>,
    bytes: usize,
    /// When it was last drawn (the cache's clock).
    used: u64,
}

/// Halved copies of bitmaps, one set per bitmap id, within a byte budget
/// (the least recently drawn go first). A new version of a texture is
/// halved into the buffers of the old one, so a video drawn small does not
/// allocate per frame. A renderer keeps one across frames; see
/// [`FramebufferCanvas::with_mips`](super::FramebufferCanvas::with_mips).
pub struct MipCache {
    entries: BTreeMap<u64, Entry>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

impl Default for MipCache {
    fn default() -> Self {
        Self::with_budget(DEFAULT_BUDGET)
    }
}

impl MipCache {
    /// A cache keeping at most `budget` bytes of halvings (a bitmap whose
    /// halvings alone are larger is halved each time it is drawn).
    pub fn with_budget(budget: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            bytes: 0,
            budget,
            clock: 0,
        }
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The halving of `bitmap` to draw it `w` × `h` pixels from; `None`: the
    /// bitmap itself (drawn at more than half its size).
    pub(crate) fn level(&mut self, bitmap: &Bitmap, w: u64, h: u64) -> Option<Bitmap> {
        let (bw, bh) = (u64::from(bitmap.width()), u64::from(bitmap.height()));
        let mut depth = 0;
        while w > 0 && h > 0 && (bw >> (depth + 1)) >= w && (bh >> (depth + 1)) >= h {
            depth += 1;
        }
        if depth == 0 {
            return None;
        }
        self.clock += 1;
        let id = bitmap.id();
        let entry = self.entries.entry(id).or_insert(Entry {
            version: bitmap.version(),
            valid: 0,
            levels: Vec::new(),
            bytes: 0,
            used: 0,
        });
        entry.used = self.clock;
        if entry.version != bitmap.version() {
            entry.version = bitmap.version();
            entry.valid = 0;
        }
        let before = entry.bytes;
        while entry.valid < depth {
            let i = entry.valid;
            let (done, rest) = entry.levels.split_at_mut(i);
            let src = done.last().unwrap_or(bitmap);
            let fresh = match rest.first_mut() {
                Some(level) if same_size(level, half_size(src)) => {
                    halve_into(src, level);
                    None
                }
                Some(level) => {
                    *level = halve(src);
                    None
                }
                None => Some(halve(src)),
            };
            entry.levels.extend(fresh);
            entry.valid += 1;
        }
        entry.bytes = entry.levels.iter().map(|l| l.pixels().len()).sum();
        self.bytes = self.bytes + entry.bytes - before;
        let level = entry.levels[depth - 1].clone();
        if entry.bytes > self.budget {
            // Halvings alone over the budget: drawn this once, not kept (it
            // would push every other entry out).
            if let Some(e) = self.entries.remove(&id) {
                self.bytes -= e.bytes;
            }
            return Some(level);
        }
        self.evict(id);
        Some(level)
    }

    /// Least recently drawn first, until within the budget; never `keep`.
    fn evict(&mut self, keep: u64) {
        while self.bytes > self.budget {
            let oldest = self
                .entries
                .iter()
                .filter(|(k, _)| **k != keep)
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| *k);
            let Some(key) = oldest else { return };
            if let Some(e) = self.entries.remove(&key) {
                self.bytes -= e.bytes;
            }
        }
    }
}

/// The size of `bitmap`'s halving (at least 1 px).
fn half_size(bitmap: &Bitmap) -> (u32, u32) {
    ((bitmap.width() / 2).max(1), (bitmap.height() / 2).max(1))
}

fn same_size(bitmap: &Bitmap, size: (u32, u32)) -> bool {
    (bitmap.width(), bitmap.height()) == size
}

/// `bitmap` at half its size, in a new buffer.
pub(crate) fn halve(bitmap: &Bitmap) -> Bitmap {
    let (w, h) = half_size(bitmap);
    let mut out =
        Bitmap::from_bgra(w, h, alloc::vec![0; w as usize * h as usize * 4]).expect("sized");
    halve_into(bitmap, &mut out);
    out
}

/// `bitmap` at half its size into `out` (sized by `half_size`), each pixel
/// the alpha-weighted mean of the (up to) 2 × 2 it covers.
fn halve_into(bitmap: &Bitmap, out: &mut Bitmap) {
    let (sw, sh) = (bitmap.width() as usize, bitmap.height() as usize);
    let w = out.width() as usize;
    let src = bitmap.pixels();
    out.edit(|out| {
        for (i, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let (mut acc, mut alpha, mut n) = ([0u32; 3], 0u32, 0u32);
            for sy in (2 * y)..(2 * y + 2).min(sh) {
                for sx in (2 * x)..(2 * x + 2).min(sw) {
                    let p = &src[(sy * sw + sx) * 4..][..4];
                    let a = u32::from(p[3]);
                    for (ch, sum) in acc.iter_mut().enumerate() {
                        *sum += u32::from(p[ch]) * a;
                    }
                    alpha += a;
                    n += 1;
                }
            }
            for (p, sum) in px[..3].iter_mut().zip(acc) {
                *p = (sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
            }
            px[3] = ((alpha + n / 2) / n) as u8;
        }
    });
}
