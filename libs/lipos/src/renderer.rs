// SPDX-License-Identifier: MIT OR Apache-2.0
//! Renderer trait — abstract rendering backend.
//!
//! `TargetRenderer` is the CPU software rasterizer over any `PixelTarget`;
//! another backend implements the same trait without changing widget code.
//!
//! # Object safety
//!
//! `Renderer` is object-safe; use `Box<dyn Renderer>` to store a
//! heap-allocated renderer when the concrete type is unknown at compile time.
//!
//! # Lifetime note
//!
//! `FramebufferCanvas<'fb>` borrows pixels from the `PixelTarget`. The closure pattern
//! in `render()` confines that borrow to the stack frame, avoiding any
//! self-referential struct or lifetime gymnastics.

extern crate alloc;

use alloc::rc::Rc;
use core::cell::{Ref, RefCell};

use crate::canvas::{Canvas, FramebufferCanvas};
use crate::layout::Rect;
use crate::target::{PixelRect, PixelTarget};

// ─── Renderer ──────────────────────────────────────────────────────────────

/// Abstract rendering backend.
///
/// # Contract
///
/// - Call `render()` once per frame, after collecting dirty rects via `DirtyRect`.
/// - All painting must happen inside the `draw` closure — canvas is invalid after return.
/// - `damage` is advisory to drawing but is submitted precisely by compatible backends.
pub trait Renderer {
    /// Run a paint closure with exclusive canvas access, then submit the frame.
    ///
    /// `damage`: the screen region that changed this frame. `None` = full surface.
    fn render(&mut self, damage: Option<Rect>, draw: &mut dyn FnMut(&mut dyn Canvas));

    /// Surface dimensions in pixels as `(width, height)`.
    fn size(&self) -> (u32, u32);
}

// ─── TargetRenderer ──────────────────────────────────────────────────────────

/// CPU renderer drawing into a [`PixelTarget`] through `FramebufferCanvas`.
///
/// The `FramebufferCanvas<'fb>` borrow is confined to the `render()` call
/// stack frame — no heap allocation, no unsafe, no self-referential struct.
/// `TargetRenderer<BufferTarget>` is the headless/test renderer.
pub struct TargetRenderer<T: PixelTarget> {
    target: SharedTarget<T>,
    /// Halvings of bitmaps drawn small, kept across frames.
    mips: crate::canvas::MipCache,
}

/// Single-threaded shared access to a target.
///
/// Lets a [`TargetRenderer`] and a platform's lifecycle runner (which resizes
/// the target) work on the same target without duplicating its ownership.
pub type SharedTarget<T> = Rc<RefCell<T>>;

impl<T: PixelTarget> TargetRenderer<T> {
    /// Create a renderer that takes sole ownership of `target`.
    pub fn new(target: T) -> Self {
        Self::from_shared(Rc::new(RefCell::new(target)))
    }

    /// Create a renderer for a target already shared with a lifecycle runner.
    pub fn from_shared(target: SharedTarget<T>) -> Self {
        Self {
            target,
            mips: crate::canvas::MipCache::default(),
        }
    }

    /// Borrow the target, e.g. to read a headless frame.
    ///
    /// # Panics
    /// Panics while a frame is being rendered into it.
    pub fn target(&self) -> Ref<'_, T> {
        self.target.borrow()
    }

    /// Unwrap the target (e.g. for IPC cleanup after app exit).
    ///
    /// # Panics
    /// Panics when another lifecycle or renderer handle is still alive.
    pub fn into_target(self) -> T {
        match Rc::try_unwrap(self.target) {
            Ok(target) => target.into_inner(),
            Err(_) => panic!("TargetRenderer target is still shared"),
        }
    }
}

impl<T: PixelTarget> Renderer for TargetRenderer<T> {
    fn render(&mut self, damage: Option<Rect>, draw: &mut dyn FnMut(&mut dyn Canvas)) {
        let mut target = self.target.borrow_mut();
        let (w, h) = target.size();
        {
            let stride = u32::try_from(target.stride()).unwrap_or(u32::MAX);
            let mut canvas =
                FramebufferCanvas::new(target.pixels_mut(), stride, w, h).with_mips(&mut self.mips);
            draw(&mut canvas);
        }
        match damage {
            None => target.damage_all(),
            Some(damage) => {
                if let Some(rect) = clipped_damage(damage, w, h) {
                    target.damage(rect);
                }
            }
        }
    }

    fn size(&self) -> (u32, u32) {
        self.target.borrow().size()
    }
}

/// Convert Lipos float bounds into a clipped, outward-rounded surface rectangle.
pub fn clipped_damage(damage: Rect, width: u32, height: u32) -> Option<PixelRect> {
    if damage.w <= 0.0
        || damage.h <= 0.0
        || !damage.x.is_finite()
        || !damage.y.is_finite()
        || !damage.w.is_finite()
        || !damage.h.is_finite()
    {
        return None;
    }
    let right = damage.x + damage.w;
    let bottom = damage.y + damage.h;
    if !right.is_finite() || !bottom.is_finite() {
        return None;
    }
    let left = damage.x.max(0.0).min(width as f32);
    let top = damage.y.max(0.0).min(height as f32);
    let right = right.max(0.0).min(width as f32);
    let bottom = bottom.max(0.0).min(height as f32);
    let x = floor_nonnegative(left);
    let y = floor_nonnegative(top);
    let right = ceil_nonnegative(right);
    let bottom = ceil_nonnegative(bottom);
    (right > x && bottom > y).then_some(PixelRect {
        x: x as i32,
        y: y as i32,
        w: right - x,
        h: bottom - y,
    })
}

/// Convert a bounded non-negative finite float to its integer floor in `no_std`.
fn floor_nonnegative(value: f32) -> u32 {
    value as u32
}

/// Convert a bounded non-negative finite float to its integer ceiling in `no_std`.
fn ceil_nonnegative(value: f32) -> u32 {
    let truncated = floor_nonnegative(value);
    truncated.saturating_add(u32::from((truncated as f32) < value))
}

#[cfg(test)]
mod tests;
