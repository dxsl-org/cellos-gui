// SPDX-License-Identifier: MIT
//! Animation engine — easing, tweens, and animated signals for Lipos v2.
//!
//! # Design
//!
//! Animations are driven by the caller supplying elapsed milliseconds via
//! `App::tick_with_dt(events, dt_ms)`. Each registered `Animatable` is
//! advanced by `dt_ms` per tick. Animated values flow back through `Signal<f32>`
//! which trigger dirty-rect marks and partial repaints — no special wiring needed.
//!
//! # Usage
//!
//! ```rust,ignore
//! let mut battery = AnimatedSignal::new(0.0_f32);
//! let bar = ProgressBar::new(battery.signal());
//!
//! let mut app = App::new(Box::new(bar), renderer);
//! app.add_animation(Box::new(battery));
//!
//! // Later, animate to a new value over 400ms:
//! // battery is moved into app, so drive it from a shared Signal<f32> instead
//! ```

extern crate alloc;

use alloc::rc::Rc;
use core::cell::RefCell;

use crate::signal::Signal;

// ─── Animatable ──────────────────────────────────────────────────────────────

/// Object-safe interface for time-driven animations.
///
/// `App` stores `Box<dyn Animatable>` and calls `tick(dt_ms)` each frame.
pub trait Animatable {
    /// Advance by `dt_ms` milliseconds. Returns `true` if a signal was updated
    /// (i.e. a repaint may be needed). Returning `false` means the animation is
    /// idle — no repaints are triggered.
    fn tick(&mut self, dt_ms: u32) -> bool;

    /// True while an animation is actively running.
    fn is_active(&self) -> bool;
}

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

// ─── Tween ───────────────────────────────────────────────────────────────────

/// Single-value interpolator with configurable easing.
///
/// Advance with `tick(dt_ms)` — returns the current interpolated value.
/// Once `is_done()` is true, `tick()` returns `end` and is a no-op.
pub struct Tween {
    start: f32,
    end: f32,
    duration_ms: u32,
    elapsed_ms: u32,
    easing: fn(f32) -> f32,
}

impl Tween {
    /// Interpolate `start` to `end` over `duration_ms` (clamped to at least 1) with `ease_in_out`.
    pub fn new(start: f32, end: f32, duration_ms: u32) -> Self {
        Self {
            start,
            end,
            duration_ms: duration_ms.max(1),
            elapsed_ms: 0,
            easing: easing::ease_in_out,
        }
    }

    /// Override the default `ease_in_out` easing.
    pub fn with_easing(mut self, f: fn(f32) -> f32) -> Self {
        self.easing = f;
        self
    }

    /// Advance by `dt_ms` and return the current interpolated value.
    pub fn tick(&mut self, dt_ms: u32) -> f32 {
        self.elapsed_ms = (self.elapsed_ms + dt_ms).min(self.duration_ms);
        let t = self.elapsed_ms as f32 / self.duration_ms as f32;
        let t_eased = (self.easing)(t.clamp(0.0, 1.0));
        self.start + (self.end - self.start) * t_eased
    }

    /// True when the animation has reached its end value.
    pub fn is_done(&self) -> bool {
        self.elapsed_ms >= self.duration_ms
    }

    /// Current value without advancing time.
    pub fn current(&self) -> f32 {
        let t = (self.elapsed_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0);
        self.start + (self.end - self.start) * (self.easing)(t)
    }
}

// ─── AnimatedSignal ──────────────────────────────────────────────────────────

/// Combines a `Signal<f32>` with an active `Tween` to produce smooth value transitions.
///
/// Register a clone with `App::add_animation()` and keep another: clones
/// share the value and the running tween, so `animate_to()` on the kept handle
/// drives what the app ticks. Pass `signal()` to widgets — they observe the
/// signal normally, unaware of the underlying animation.
///
/// # Example
///
/// ```rust,ignore
/// let battery = AnimatedSignal::new(0.0_f32);
/// let bar = ProgressBar::new(battery.signal());
/// app.add_animation(Box::new(battery.clone()));
/// battery.animate_to(0.8, 300);
/// ```
#[derive(Clone)]
pub struct AnimatedSignal {
    signal: Signal<f32>,
    tween: Rc<RefCell<Option<Tween>>>,
}

impl AnimatedSignal {
    /// A signal holding `initial` with no animation running.
    pub fn new(initial: f32) -> Self {
        Self {
            signal: Signal::new(initial),
            tween: Rc::new(RefCell::new(None)),
        }
    }

    /// Clone the inner signal handle for passing to widgets.
    pub fn signal(&self) -> Signal<f32> {
        self.signal.clone()
    }

    /// Set the value immediately (no animation).
    pub fn set(&self, value: f32) {
        self.signal.set(value);
    }

    /// Start a smooth transition to `target` over `duration_ms` milliseconds.
    ///
    /// Cancels any in-progress animation and starts from the current value.
    pub fn animate_to(&self, target: f32, duration_ms: u32) {
        let start = *self.signal.get();
        *self.tween.borrow_mut() = Some(Tween::new(start, target, duration_ms));
    }

    /// Start animation with explicit start value (useful when resetting mid-animation).
    pub fn animate_from_to(&self, from: f32, to: f32, duration_ms: u32) {
        self.signal.set(from);
        *self.tween.borrow_mut() = Some(Tween::new(from, to, duration_ms));
    }

    /// True when an animation is currently running.
    pub fn animating(&self) -> bool {
        self.tween.borrow().is_some()
    }
}

impl Animatable for AnimatedSignal {
    fn tick(&mut self, dt_ms: u32) -> bool {
        // Release the tween borrow before `set`: a subscriber may restart it.
        let value = {
            let mut slot = self.tween.borrow_mut();
            let Some(tween) = slot.as_mut() else {
                return false;
            };
            let value = tween.tick(dt_ms);
            if tween.is_done() {
                *slot = None;
            }
            value
        };
        self.signal.set(value);
        true
    }

    fn is_active(&self) -> bool {
        self.animating()
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn tween_reaches_end() {
        let mut tw = Tween::new(0.0, 1.0, 200);
        let v = tw.tick(200);
        assert!((v - 1.0).abs() < 1e-6, "expected 1.0, got {v}");
        assert!(tw.is_done());
    }

    #[test]
    fn tween_clamps_overshoot() {
        let mut tw = Tween::new(0.0, 1.0, 100);
        tw.tick(300); // overshoot by 200ms
        assert!(tw.is_done());
        assert!((tw.current() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_kept_clone_drives_the_registered_animation() {
        let kept = AnimatedSignal::new(0.0_f32);
        let mut registered: alloc::boxed::Box<dyn Animatable> =
            alloc::boxed::Box::new(kept.clone());
        assert!(!registered.is_active());
        kept.animate_to(1.0, 100);
        assert!(registered.is_active());
        registered.tick(100);
        assert_eq!(*kept.signal().get(), 1.0);
        assert!(!registered.is_active() && !kept.animating());
    }

    #[test]
    fn animated_signal_drives_value() {
        let mut anim = AnimatedSignal::new(0.0_f32);
        anim.animate_to(1.0, 100);
        anim.tick(50);
        let mid = *anim.signal().get();
        assert!(
            mid > 0.0 && mid < 1.0,
            "mid-animation value out of range: {mid}"
        );
        anim.tick(50);
        let end = *anim.signal().get();
        assert!((end - 1.0).abs() < 1e-5, "expected 1.0, got {end}");
    }

    #[test]
    fn easing_linear_identity() {
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert!((easing::linear(t) - t).abs() < 1e-6);
        }
    }
}
