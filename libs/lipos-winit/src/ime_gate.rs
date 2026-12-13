// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which typed text reaches the app when an input method may be on.
//!
//! An enabled input method does not mean every character comes as its
//! commit: X11 and Wayland report `Ime::Enabled` as soon as the window can
//! take input-method text, and macOS keeps it after the first composition,
//! yet plain keys (and those Vietnamese typing tools inject) still come as
//! key text. So key text is dropped only while a composition is open (a
//! non-empty preedit). winit never delivers one keystroke both as key text
//! and as a commit, so nothing is deduplicated: that could only drop
//! characters the user typed.

use winit::event::Ime;

#[derive(Debug, Default)]
pub(crate) struct ImeGate {
    /// A composition is open: its keys belong to the input method.
    preedit: bool,
}

impl ImeGate {
    /// The key text to deliver for a key press carrying `text`.
    pub(crate) fn key_text<'a>(&self, text: Option<&'a str>) -> Option<&'a str> {
        text.filter(|_| !self.preedit)
    }

    /// Follow `ime`: a non-empty preedit opens a composition; anything
    /// else (an empty preedit, a commit, the method going away) ends it.
    pub(crate) fn ime(&mut self, ime: &Ime) {
        self.preedit = matches!(ime, Ime::Preedit(text, _) if !text.is_empty());
    }
}

/// With `LIPOS_LOG_INPUT=1` in a debug build, print key and input-method
/// events as they arrive (to see what a typing tool sends). Release builds
/// never log typed text.
pub(crate) fn log(event: &winit::event::WindowEvent) {
    use winit::event::WindowEvent;
    if !cfg!(debug_assertions) || !enabled() {
        return;
    }
    match event {
        WindowEvent::KeyboardInput { event, .. } => eprintln!(
            "lipos input: key {:?} {:?} text {:?}",
            event.logical_key, event.state, event.text
        ),
        WindowEvent::Ime(ime) => eprintln!("lipos input: ime {ime:?}"),
        _ => {}
    }
}

fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LIPOS_LOG_INPUT").is_some_and(|v| v == "1"))
}

#[cfg(test)]
mod tests {
    use super::{Ime, ImeGate};

    fn preedit(text: &str) -> Ime {
        Ime::Preedit(text.into(), Some((0, 0)))
    }

    #[test]
    fn key_text_accepted_when_ime_enabled_without_preedit() {
        let mut gate = ImeGate::default();
        gate.ime(&Ime::Enabled);
        assert_eq!(gate.key_text(Some("đ")), Some("đ"));
    }

    #[test]
    fn key_text_dropped_during_preedit() {
        let mut gate = ImeGate::default();
        gate.ime(&Ime::Enabled);
        gate.ime(&preedit("a"));
        assert_eq!(gate.key_text(Some("a")), None);
        // winit ends every composition with an empty preedit before the commit.
        gate.ime(&preedit(""));
        gate.ime(&Ime::Commit("á".into()));
        assert_eq!(gate.key_text(Some("b")), Some("b"));
    }

    #[test]
    fn the_method_going_away_ends_the_composition() {
        let mut gate = ImeGate::default();
        gate.ime(&preedit("Đã"));
        gate.ime(&Ime::Disabled);
        assert_eq!(gate.key_text(Some(" ")), Some(" "));
    }
}
