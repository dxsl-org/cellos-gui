// SPDX-License-Identifier: MIT OR Apache-2.0
//! Timer — runs a handler every interval while running. Takes no space.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;

struct State {
    interval: Value<i32>,
    running: Value<bool>,
    repeat: bool,
    on_triggered: Box<dyn Fn()>,
    /// Milliseconds since the last trigger (or the start).
    elapsed: Cell<u32>,
}

impl State {
    fn interval(&self) -> u32 {
        u32::try_from(*self.interval.get()).unwrap_or(0)
    }

    fn live(&self) -> bool {
        *self.running.get() && self.interval() > 0
    }
}

impl Clock for State {
    fn advance(&self, dt_ms: u32) {
        if !self.live() {
            self.elapsed.set(0);
            return;
        }
        let interval = self.interval();
        let elapsed = self.elapsed.get().saturating_add(dt_ms);
        if elapsed < interval {
            self.elapsed.set(elapsed);
            return;
        }
        if !self.repeat {
            self.elapsed.set(0);
            self.running.set(false);
            (self.on_triggered)();
            return;
        }
        // One trigger per whole interval, so a count of ticks keeps time
        // through a slow frame; past `MAX_CATCH_UP` the rest is dropped.
        let due = elapsed / interval;
        self.elapsed.set(elapsed % interval);
        for _ in 0..due.min(MAX_CATCH_UP) {
            (self.on_triggered)();
            if !self.live() {
                break;
            }
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        self.live()
            .then(|| self.interval().saturating_sub(self.elapsed.get()))
    }
}

/// The most triggers one tick fires; a longer gap (a suspended machine) drops
/// the rest.
const MAX_CATCH_UP: u32 = 100;

/// Runs [`on_triggered`](Self::on_triggered) every `interval` milliseconds
/// while `running`. It is a node so it lives as long as its place in the
/// tree, but it takes no space and draws nothing. Time comes from the app's
/// ticks (`App::tick_with_dt`); a tick longer than the interval fires once per
/// interval it covers (at most 100 times).
///
/// ```
/// use lipos::prelude::*;
///
/// let seconds = Signal::new(0);
/// let clock = Timer::new(1000).on_triggered({
///     let seconds = seconds.clone();
///     move || seconds.update(|s| *s += 1)
/// });
/// # let _ = clock;
/// ```
pub struct Timer {
    state: Rc<State>,
}

impl Timer {
    /// A running, repeating timer of `interval_ms` milliseconds.
    pub fn new(interval_ms: impl Into<Value<i32>>) -> Self {
        Self {
            state: Rc::new(State {
                interval: interval_ms.into(),
                running: Value::constant(true),
                repeat: true,
                on_triggered: Box::new(|| {}),
                elapsed: Cell::new(0),
            }),
        }
    }

    fn state(mut self, f: impl FnOnce(&mut State)) -> Self {
        f(Rc::get_mut(&mut self.state).expect("set while building"));
        self
    }

    /// Whether it counts; stopping it restarts the count.
    pub fn running(self, running: impl Into<Value<bool>>) -> Self {
        let running = running.into();
        self.state(|s| s.running = running)
    }

    /// `false`: fire once, then set `running` to `false`.
    pub fn repeat(self, repeat: bool) -> Self {
        self.state(|s| s.repeat = repeat)
    }

    /// What each interval does.
    pub fn on_triggered(self, f: impl Fn() + 'static) -> Self {
        self.state(|s| s.on_triggered = Box::new(f))
    }

    /// The `running` signal, to start or stop it from elsewhere.
    pub fn running_signal(&self) -> Signal<bool> {
        Signal::clone(&self.state.running)
    }
}

impl Node for Timer {
    fn layout(&mut self, _c: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        Size::ZERO
    }

    fn bounds(&self) -> Rect {
        Rect::ZERO
    }

    fn paint(&self, _cx: &mut RenderCtx<'_>) {}

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn is_collapsed(&self) -> bool {
        true
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.state.clone();
        region.borrow_mut().add_clock(&clock);
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::testing::Harness;

    fn counting(interval: i32) -> (Timer, Signal<i32>) {
        let fired = Signal::new(0);
        let f = fired.clone();
        (
            Timer::new(interval).on_triggered(move || f.update(|n| *n += 1)),
            fired,
        )
    }

    #[test]
    fn a_repeating_timer_fires_once_per_interval() {
        let (timer, fired) = counting(100);
        let mut ui = Harness::new(lipos_column(timer), (10, 10));
        ui.frame();
        for _ in 0..62 {
            ui.advance(16); // ~1 s at 60 Hz
        }
        assert_eq!(*fired.get(), 9, "992 ms: nine full intervals");
        ui.advance(16);
        assert_eq!(*fired.get(), 10);
    }

    #[test]
    fn a_slow_tick_fires_for_each_interval_and_a_stopped_timer_lets_the_app_sleep() {
        let (timer, fired) = counting(100);
        let running = timer.running_signal();
        let mut ui = Harness::new(lipos_column(timer), (10, 10));
        ui.frame();
        assert!(ui.app().has_timers());
        assert_eq!(ui.app().next_deadline(), Some(100));
        ui.advance(1050);
        assert_eq!(*fired.get(), 10, "one trigger per interval the tick covers");
        ui.advance(50);
        assert_eq!(*fired.get(), 11, "the remainder carries over");
        ui.advance(60_000);
        assert_eq!(*fired.get(), 111, "a long gap fires at most 100 times");
        running.set(false);
        ui.advance(16);
        assert!(!ui.app().has_timers());
        assert_eq!(ui.app().next_deadline(), None);
    }

    #[test]
    fn a_one_shot_timer_stops_itself() {
        let (timer, fired) = counting(50);
        let timer = timer.repeat(false);
        let running = timer.running_signal();
        let mut ui = Harness::new(lipos_column(timer), (10, 10));
        ui.frame();
        ui.advance(60);
        ui.advance(60);
        assert_eq!((*fired.get(), *running.get()), (1, false));
    }

    fn lipos_column(timer: Timer) -> FlexBox {
        FlexBox::column()
            .gap(8.0)
            .child(Text::new("a"))
            .child(timer)
            .child(Text::new("b"))
    }
}
