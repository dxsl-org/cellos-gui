// SPDX-License-Identifier: MIT OR Apache-2.0
//! Smooth wheel scrolling: a notch's distance is spent over a few frames,
//! fast at first, as an app clock.

extern crate alloc;
use core::cell::{Cell, RefCell};

use crate::dirty::{Clock, DirtyRegion};

/// Time constant of the ease-out, milliseconds: ~95 % of a notch is spent
/// in three of them.
const EASE_MS: f32 = 40.0;

/// Scroll distance (pixels; positive moves the content down) still to go,
/// and what the list has not applied yet.
#[derive(Default)]
pub(crate) struct Motion {
    remaining: Cell<f32>,
    /// Moved since the list's last layout.
    step: Cell<f32>,
    region: RefCell<Option<DirtyRegion>>,
}

impl Motion {
    /// Glide `px` further.
    pub(crate) fn add(&self, px: f32) {
        self.remaining.set(self.remaining.get() + px);
    }

    /// Jump `px` at the next layout (a touchpad's exact pixels).
    pub(crate) fn jump(&self, px: f32) {
        self.step.set(self.step.get() + px);
    }

    /// Take what moved since the last call.
    pub(crate) fn take_step(&self) -> f32 {
        self.step.replace(0.0)
    }

    /// Stop gliding (a jump elsewhere was asked for).
    pub(crate) fn stop(&self) {
        self.remaining.set(0.0);
        self.step.set(0.0);
    }

    pub(crate) fn moving(&self) -> bool {
        self.remaining.get() != 0.0 || self.step.get() != 0.0
    }

    pub(crate) fn watch(&self, region: DirtyRegion) {
        *self.region.borrow_mut() = Some(region);
    }
}

impl Clock for Motion {
    fn advance(&self, dt_ms: u32) {
        let left = self.remaining.get();
        if left == 0.0 || dt_ms == 0 {
            return;
        }
        // Whole pixels, so the list can move its drawn pixels (a blit).
        let k = 1.0 - libm::expf(-(dt_ms as f32) / EASE_MS);
        let mut moved = libm::roundf(left * k);
        if moved == 0.0 || (left - moved).abs() < 1.0 {
            moved = left;
        }
        self.remaining.set(left - moved);
        self.step.set(self.step.get() + moved);
        if let Some(region) = &*self.region.borrow() {
            region.borrow_mut().request_layout_in_place();
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        (self.remaining.get() != 0.0).then_some(0)
    }
}
