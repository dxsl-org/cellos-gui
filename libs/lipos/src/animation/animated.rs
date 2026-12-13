// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Animated`]: a value that moves to each new target over time.

extern crate alloc;
use alloc::rc::Rc;
use core::cell::{Cell, RefCell};

use crate::canvas::Color;
use crate::dirty::Clock;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;

/// Values an animation can move between.
pub trait Lerp: Clone + PartialEq + 'static {
    /// The value `t` (0 to 1) of the way from `self` to `to`.
    fn lerp(&self, to: &Self, t: f32) -> Self;
}

impl Lerp for f32 {
    fn lerp(&self, to: &Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl Lerp for Color {
    fn lerp(&self, to: &Self, t: f32) -> Self {
        let ch = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t + 0.5) as u8;
        Color::rgba(
            ch(self.r(), to.r()),
            ch(self.g(), to.g()),
            ch(self.b(), to.b()),
            ch(self.a(), to.a()),
        )
    }
}

impl Lerp for crate::layout::Point {
    fn lerp(&self, to: &Self, t: f32) -> Self {
        Self::new(self.x.lerp(&to.x, t), self.y.lerp(&to.y, t))
    }
}

impl Lerp for crate::layout::Size {
    fn lerp(&self, to: &Self, t: f32) -> Self {
        Self::new(self.w.lerp(&to.w, t), self.h.lerp(&to.h, t))
    }
}

impl Lerp for crate::layout::Rect {
    fn lerp(&self, to: &Self, t: f32) -> Self {
        Self::new(
            self.x.lerp(&to.x, t),
            self.y.lerp(&to.y, t),
            self.w.lerp(&to.w, t),
            self.h.lerp(&to.h, t),
        )
    }
}

/// Entry by entry: exact for moves and scales; a rotation passes through
/// a slight squash halfway (animate an angle and build the transform from
/// it for a true turn).
impl Lerp for crate::math::Affine {
    fn lerp(&self, to: &Self, t: f32) -> Self {
        let mut out = self.0;
        for (o, b) in out.iter_mut().zip(to.0) {
            *o = o.lerp(&b, t);
        }
        Self(out)
    }
}

struct Run<T> {
    from: T,
    to: T,
    elapsed: u32,
}

pub(crate) struct State<T: Lerp> {
    shown: Signal<T>,
    run: RefCell<Option<Run<T>>>,
    duration: u32,
    easing: fn(f32) -> f32,
    /// The target; kept alive with its tracking.
    target: Value<T>,
    _follow: Cell<Option<SubscriptionHandle>>,
    /// Set once the value is on screen; until then a new target is taken
    /// at once, so a value set while building the app does not animate.
    painted: Rc<Cell<bool>>,
}

impl<T: Lerp> Clock for State<T> {
    fn advance(&self, dt_ms: u32) {
        let next = {
            let mut run = self.run.borrow_mut();
            let Some(r) = run.as_mut() else {
                return;
            };
            r.elapsed = if crate::theme::reduced_motion() {
                self.duration
            } else {
                r.elapsed.saturating_add(dt_ms).min(self.duration)
            };
            let t = (self.easing)(r.elapsed as f32 / self.duration as f32);
            let value = r.from.lerp(&r.to, t);
            if r.elapsed >= self.duration {
                *run = None;
            }
            value
        };
        // The borrow is released: a subscriber may read this animation.
        self.shown.set(next);
    }

    fn next_deadline(&self) -> Option<u32> {
        self.run.borrow().as_ref().map(|_| 0)
    }
}

/// A value that follows `target`, moving from what it shows to each new
/// target over `duration_ms` milliseconds along `easing`
/// ([`easing`](super::easing)). Show [`signal`](Self::signal); place the
/// widget inside [`Animate`](crate::widgets::Animate) with this value so the
/// app runs it.
///
/// ```
/// use lipos::prelude::*;
/// use lipos::animation::{easing, Animated};
///
/// let hovered = Signal::new(false);
/// let fade = Animated::new(hovered.map(|h| if *h { 1.0 } else { 0.4 }), 200, easing::ease_out);
/// let button = Animate::new(Decoration::new(Button::new("Go")).opacity(fade.signal())).with(&fade);
/// # let _ = button;
/// ```
#[derive(Clone)]
pub struct Animated<T: Lerp> {
    pub(crate) state: Rc<State<T>>,
}

impl<T: Lerp> Animated<T> {
    /// Follow `target`, starting at its current value. Until an
    /// [`Animate`](crate::widgets::Animate) holding it first paints, a new
    /// target is shown at once: values set while building the app do not
    /// animate.
    pub fn new(target: impl Into<Value<T>>, duration_ms: u32, easing: fn(f32) -> f32) -> Self {
        let target: Value<T> = target.into();
        let start = target.get().clone();
        let state = Rc::new(State {
            shown: Signal::new(start),
            run: RefCell::new(None),
            duration: duration_ms.max(1),
            easing,
            target,
            _follow: Cell::new(None),
            painted: Rc::new(Cell::new(false)),
        });
        let weak = Rc::downgrade(&state);
        let handle = state.target.subscribe(move || {
            let Some(s) = weak.upgrade() else {
                return;
            };
            let to = s.target.get().clone();
            if !s.painted.get() {
                *s.run.borrow_mut() = None;
                s.shown.set(to);
                return;
            }
            let from = s.shown.get().clone();
            *s.run.borrow_mut() = (from != to).then_some(Run {
                from,
                to,
                elapsed: 0,
            });
        });
        state._follow.set(Some(handle));
        Self { state }
    }

    /// What to show: the animated value.
    pub fn signal(&self) -> Signal<T> {
        self.state.shown.clone()
    }

    /// Whether it is moving.
    pub fn animating(&self) -> bool {
        self.state.run.borrow().is_some()
    }

    pub(crate) fn clock(&self) -> Rc<dyn Clock> {
        self.state.clone()
    }

    /// The flag [`Animate`](crate::widgets::Animate) sets when it paints.
    pub(crate) fn painted(&self) -> Rc<Cell<bool>> {
        self.state.painted.clone()
    }
}
