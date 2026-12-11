// SPDX-License-Identifier: MIT OR Apache-2.0
//! Animation: [`Animated`] values that move to each new target over time, and
//! the [`easing`] curves they follow.
//!
//! Time comes from `App::tick_with_dt(events, dt_ms)`. An `Animated` runs while
//! an [`Animate`](crate::widgets::Animate) holding it is in the tree; its value
//! is a `Signal`, so what shows it repaints like any signal change.

mod animated;
pub use animated::{Animated, Lerp};

// ─── Easing ──────────────────────────────────────────────────────────────────

/// Standard easing functions. Input `t ∈ [0.0, 1.0]`, output `∈ [0.0, 1.0]`.
pub mod easing {
    /// Identity: constant speed.
    #[inline]
    pub fn linear(t: f32) -> f32 {
        t
    }
    /// Quadratic: starts slow, accelerates.
    #[inline]
    pub fn ease_in(t: f32) -> f32 {
        t * t
    }
    /// Quadratic: starts fast, decelerates.
    #[inline]
    pub fn ease_out(t: f32) -> f32 {
        t * (2.0 - t)
    }
    /// Quadratic: slow at both ends, fastest at `t = 0.5`.
    #[inline]
    pub fn ease_in_out(t: f32) -> f32 {
        if t < 0.5 {
            2.0 * t * t
        } else {
            -1.0 + (4.0 - 2.0 * t) * t
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_linear_identity() {
        assert_eq!(easing::linear(0.5), 0.5);
    }
}
