// SPDX-License-Identifier: MIT OR Apache-2.0
//! Spinner — a ring of dots that turns while work of unknown length runs,
//! or fills as a known fraction completes.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;

/// Dots around the ring.
const DOTS: usize = 12;
/// Milliseconds per dot the turning ring advances.
const TURN_MS: u32 = 80;
/// The dots' centres on a unit circle, clockwise from 12 o'clock (no trig
/// in `no_std`).
const RING: [(f32, f32); DOTS] = [
    (0.0, -1.0),
    (0.5, -0.866),
    (0.866, -0.5),
    (1.0, 0.0),
    (0.866, 0.5),
    (0.5, 0.866),
    (0.0, 1.0),
    (-0.5, 0.866),
    (-0.866, 0.5),
    (-1.0, 0.0),
    (-0.866, -0.5),
    (-0.5, -0.866),
];

/// Time for a turning spinner: the dot at the head, advanced by the app.
struct Turn {
    elapsed: Cell<u32>,
    head: Signal<u32>,
    turning: Cell<bool>,
}

impl Clock for Turn {
    fn advance(&self, dt_ms: u32) {
        if !self.turning.get() {
            return;
        }
        let elapsed = self.elapsed.get().saturating_add(dt_ms);
        self.elapsed.set(elapsed % TURN_MS);
        let steps = elapsed / TURN_MS;
        if steps > 0 {
            self.head.update(|h| *h = (*h + steps) % DOTS as u32);
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        self.turning.get().then(|| TURN_MS - self.elapsed.get())
    }
}

/// A busy indicator as tall as a line of text: by default its ring turns;
/// with a [`progress`](Self::progress) `f` in `[0, 1]` the first `f` of its
/// dots are lit instead. It asks for frames only while it turns and is shown.
pub struct Spinner {
    progress: Option<Value<f32>>,
    turn: Rc<Turn>,
    bounds: Cell<Rect>,
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl Spinner {
    /// A turning spinner.
    pub fn new() -> Self {
        Self {
            progress: None,
            turn: Rc::new(Turn {
                elapsed: Cell::new(0),
                head: Signal::new(0),
                turning: Cell::new(true),
            }),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Light the first `progress` (0 to 1) of the dots instead of turning.
    pub fn progress(mut self, progress: impl Into<Value<f32>>) -> Self {
        self.progress = Some(progress.into());
        self
    }
}

impl Node for Spinner {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let side = (cx.font.line_height() + 4.0).max(16.0);
        let size = constraints.constrain(Size::new(side, side));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let side = b.w.min(b.h);
        let dot = (side / 6.0).max(2.0);
        let radius = (side - dot) * 0.5;
        let (mx, my) = (b.x + b.w * 0.5, b.y + b.h * 0.5);
        let progress = self.progress.as_ref().map(|p| *p.get());
        let head = *self.turn.head.get() as usize;
        let lit = cx.theme.accent();
        let unlit = cx.theme.slider_track();
        for (i, (ux, uy)) in RING.iter().enumerate() {
            let color = match progress {
                Some(f) if (i as f32) < f.clamp(0.0, 1.0) * DOTS as f32 => lit,
                Some(_) => unlit,
                None => {
                    // The head is solid; the trail behind it fades.
                    let behind = (head + DOTS - i) % DOTS;
                    let alpha = 255 - (behind * 255 / DOTS) as u32;
                    lit.with_alpha((alpha * u32::from(lit.a()) / 255) as u8)
                }
            };
            let r = Rect::new(
                mx + ux * radius - dot * 0.5,
                my + uy * radius - dot * 0.5,
                dot,
                dot,
            );
            cx.canvas
                .fill_round_rect(r, Radii::all(dot * 0.5), &Paint::from(color));
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.turn.turning.set(self.progress.is_none());
        let clock: Rc<dyn Clock> = self.turn.clone();
        region.borrow_mut().add_clock(&clock);
        let bounds = self.bounds.get();
        let r = region.clone();
        let mut handles = alloc::vec![self
            .turn
            .head
            .subscribe(move || region.borrow_mut().mark(bounds))];
        if let Some(p) = &self.progress {
            handles.push(p.subscribe(move || r.borrow_mut().mark(bounds)));
        }
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn a_turning_spinner_moves_every_80_ms_and_asks_for_frames_only_then() {
        let mut h = Harness::new(Spinner::new(), (40, 40));
        let first = h.frame();
        assert_eq!(h.app().next_deadline(), Some(TURN_MS));
        h.advance(40);
        assert!(h.frame() == first, "not yet a step");
        h.advance(40);
        assert!(h.frame() != first, "one step after 80 ms");
        let progress = Signal::new(0.5_f32);
        let mut done = Harness::new(Spinner::new().progress(progress.clone()), (40, 40));
        done.frame();
        assert_eq!(
            done.app().next_deadline(),
            None,
            "a known fraction never turns"
        );
        let half = done.frame();
        progress.set(1.0);
        assert!(done.frame() != half);
    }
}
