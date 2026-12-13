// SPDX-License-Identifier: MIT OR Apache-2.0
//! The state of the app's window (minimised, maximised, restored) as a signal
//! UI code binds to, e.g. a title bar's maximise/restore button.

use super::App;
use crate::platform::WindowState;
use crate::signal::Signal;

impl App {
    /// The window's state as the adapter last reported it; `Restored` until
    /// it reports one (and always, on a system without window states).
    pub fn window_state(&self) -> Signal<WindowState> {
        self.window_state.clone()
    }

    /// Report the window's state; adapters call it when the window was
    /// resized, minimised or uncovered. Subscribers are notified only when
    /// the state changed.
    pub fn set_window_state(&mut self, state: WindowState) {
        if *self.window_state.get() != state {
            self.window_state.set(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::platform::WindowState;
    use crate::testing::Harness;
    use crate::widgets::Text;
    use alloc::rc::Rc;
    use core::cell::Cell;

    #[test]
    fn window_state_signal_updates() {
        let mut app = Harness::new(Text::new("x"), (10, 10));
        let state = app.app().window_state();
        let seen = Rc::new(Cell::new(0));
        let counter = seen.clone();
        let _sub = state.subscribe(move || counter.set(counter.get() + 1));
        app.app().set_window_state(WindowState::Maximized);
        app.app().set_window_state(WindowState::Maximized);
        assert_eq!(*state.get(), WindowState::Maximized);
        assert_eq!(seen.get(), 1, "an unchanged state does not notify");
    }
}
