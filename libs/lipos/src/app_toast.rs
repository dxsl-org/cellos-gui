// SPDX-License-Identifier: MIT OR Apache-2.0
//! Toasts: transient notes drawn above everything at the bottom of the
//! window. Each has a [`ToastId`]; one with `duration_ms: 0` stays until it
//! is dismissed by that id.

use super::App;
use crate::widgets::toast::{Toast, ToastConfig, ToastEntry, ToastId};

impl App {
    /// Show a toast; it goes after `config.duration_ms` milliseconds, or
    /// (`0`) when [`dismiss_toast`](Self::dismiss_toast) is given the
    /// returned id.
    pub fn show_toast(&mut self, config: ToastConfig) -> ToastId {
        let id = ToastId::next();
        self.add_toast(id, config);
        id
    }

    /// Remove the toast `id` names now. Nothing happens if it is already
    /// gone.
    pub fn dismiss_toast(&mut self, id: ToastId) {
        let before = self.toast_entries.len();
        self.toast_entries.retain(|t| t.id != id);
        if self.toast_entries.len() != before {
            self.layout_dirty = true;
        }
    }

    pub(super) fn add_toast(&mut self, id: ToastId, config: ToastConfig) {
        let widget = Toast::new(&config);
        self.toast_entries.push_back(ToastEntry {
            id,
            config,
            elapsed_ms: 0,
            widget,
        });
        self.layout_dirty = true;
    }

    /// Count `dt_ms` down on the timed toasts and drop the expired ones.
    pub(super) fn advance_toasts(&mut self, dt_ms: u32) {
        if dt_ms == 0 || self.toast_entries.is_empty() {
            return;
        }
        let before = self.toast_entries.len();
        for entry in &mut self.toast_entries {
            entry.elapsed_ms = entry.elapsed_ms.saturating_add(dt_ms);
        }
        self.toast_entries
            .retain(|t| t.config.duration_ms == 0 || t.elapsed_ms < t.config.duration_ms);
        if self.toast_entries.len() != before {
            self.layout_dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::event::EventCx;
    use crate::layout::Rect;
    use crate::testing::Harness;
    use crate::widgets::{Button, ToastConfig, ToastId, ToastKind};
    use alloc::rc::Rc;
    use alloc::string::String;
    use core::cell::Cell;

    fn sticky(message: &str) -> ToastConfig {
        ToastConfig {
            message: String::from(message),
            kind: ToastKind::Info,
            duration_ms: 0,
        }
    }

    #[test]
    fn a_sticky_toast_stays_until_its_id_is_dismissed() {
        let mut h = Harness::new(crate::widgets::Space::new(0.0, 0.0), (200, 120));
        let a = h.app().show_toast(sticky("a"));
        let b = h.app().show_toast(sticky("b"));
        assert_ne!(a, b);
        h.advance(60_000);
        assert_eq!(h.app().toast_entries.len(), 2, "no timeout");
        h.app().dismiss_toast(a);
        h.frame();
        let left: alloc::vec::Vec<ToastId> = h.app().toast_entries.iter().map(|t| t.id).collect();
        assert_eq!(left, [b]);
        h.app().dismiss_toast(a);
        assert_eq!(h.app().toast_entries.len(), 1, "a gone id is ignored");
    }

    #[test]
    fn a_button_action_shows_and_dismisses_a_toast_through_the_event_context() {
        let shown: Rc<Cell<Option<ToastId>>> = Rc::default();
        let seen = Rc::clone(&shown);
        let button =
            Button::new("Toast").on_clicked_cx(move |cx: &EventCx<'_>, _: Rect| {
                match seen.take() {
                    Some(id) => cx.dismiss_toast(id),
                    None => seen.set(Some(cx.show_toast(sticky("hi")))),
                }
            });
        let mut h = Harness::new(button, (200, 120));
        h.frame();
        h.click(10.0, 10.0);
        h.frame();
        let id = shown.get().expect("the click showed a toast");
        assert_eq!(h.app().toast_entries.front().map(|t| t.id), Some(id));
        h.press(crate::event::KeyCode::Enter);
        h.frame();
        assert!(
            h.app().toast_entries.is_empty(),
            "Enter ran the action and dismissed it"
        );
    }
}
