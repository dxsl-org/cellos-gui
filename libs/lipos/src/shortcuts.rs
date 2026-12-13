// SPDX-License-Identifier: MIT OR Apache-2.0
//! Window-wide keyboard shortcuts ([`App::shortcuts`](crate::App::shortcuts)):
//! checked before the focused widget sees a key.

extern crate alloc;
use alloc::{collections::BTreeMap, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::event::{KeyCode, Modifiers};

/// A key with the modifiers held for it: `Ctrl+Shift+K`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyCombo {
    /// The key (a character key as its lower-case character).
    pub key: KeyCode,
    ctrl: bool,
    shift: bool,
    alt: bool,
    logo: bool,
}

impl KeyCombo {
    /// `key` with `modifiers`.
    pub fn new(key: KeyCode, modifiers: Modifiers) -> Self {
        let (key, shift) = match key {
            // A symbol is the character Shift made (`+` is Shift+=): the
            // character says it all, Shift is not part of the combo.
            KeyCode::Char(c) if !c.is_alphabetic() => (KeyCode::Char(c), false),
            KeyCode::Char(c) => (
                KeyCode::Char(c.to_lowercase().next().unwrap_or(c)),
                modifiers.shift,
            ),
            other => (other, modifiers.shift),
        };
        Self {
            key,
            ctrl: modifiers.ctrl,
            shift,
            alt: modifiers.alt,
            logo: modifiers.logo,
        }
    }

    /// The combo written as menus show it: modifiers and a key joined by
    /// `+` (`Ctrl+S`, `Shift+F5`, `Alt+Enter`, `Ctrl+/`). Names are case
    /// insensitive; `Cmd` is the logo key on macOS and Ctrl elsewhere,
    /// `Super`/`Win`/`Meta` the logo key. `None` for anything else.
    pub fn parse(text: &str) -> Option<Self> {
        let mut m = Modifiers::NONE;
        let mut key = None;
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        // `Ctrl++`: the last part is an empty string after a `+`.
        let (mods, last) = match parts.as_slice() {
            [rest @ .., "", ""] => (rest, "+"),
            [rest @ .., last] => (rest, *last),
            [] => return None,
        };
        for part in mods {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => m.ctrl = true,
                "shift" => m.shift = true,
                "alt" | "option" | "opt" => m.alt = true,
                "super" | "win" | "meta" | "logo" => m.logo = true,
                "cmd" | "command" if cfg!(target_os = "macos") => m.logo = true,
                "cmd" | "command" => m.ctrl = true,
                _ => return None,
            }
        }
        let lower = last.to_ascii_lowercase();
        let named = match lower.as_str() {
            "enter" | "return" => Some(KeyCode::Enter),
            "tab" => Some(KeyCode::Tab),
            "esc" | "escape" => Some(KeyCode::Escape),
            "space" => Some(KeyCode::Space),
            "backspace" => Some(KeyCode::Backspace),
            "del" | "delete" => Some(KeyCode::Delete),
            "left" => Some(KeyCode::Left),
            "right" => Some(KeyCode::Right),
            "up" => Some(KeyCode::Up),
            "down" => Some(KeyCode::Down),
            "home" => Some(KeyCode::Home),
            "end" => Some(KeyCode::End),
            "pageup" | "pgup" => Some(KeyCode::PageUp),
            "pagedown" | "pgdn" => Some(KeyCode::PageDown),
            _ => None,
        };
        let mut chars = last.chars();
        if let Some(k) = named {
            key = Some(k);
        } else if let (Some(c), None) = (chars.next(), chars.next()) {
            key = Some(KeyCode::Char(c));
        } else if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
            key = (1..=24).contains(&n).then_some(KeyCode::F(n));
        }
        key.map(|k| Self::new(k, m))
    }

    /// Whether only Shift (or nothing) is held: a key that types.
    fn types(&self) -> bool {
        !(self.ctrl || self.alt || self.logo)
    }
}

/// When a shortcut fires while a text field has the focus.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShortcutPolicy {
    /// Always, before the field sees the key.
    Always,
    /// Only while no text field has the focus (the field types the key).
    /// The default for keys without Ctrl, Alt or the logo key.
    UnlessTextFocused,
}

/// Names one added shortcut, to [`remove`](Shortcuts::remove) it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ShortcutId(u64);

struct Entry {
    id: ShortcutId,
    policy: ShortcutPolicy,
    /// Whether it applies now (a disabled menu item's does not, and leaves
    /// the key to the focused widget).
    when: Option<Rc<dyn Fn() -> bool>>,
    action: Rc<dyn Fn()>,
}

#[derive(Default)]
struct Registry {
    map: BTreeMap<KeyCombo, Vec<Entry>>,
    next: u64,
}

/// One window's shortcuts. Cloning shares them. The latest shortcut added
/// for a combo wins while it lasts.
///
/// ```
/// use lipos::prelude::*;
/// use lipos::render::{BufferTarget, TargetRenderer};
/// use lipos::shortcuts::KeyCombo;
///
/// let mut app = App::new(Text::new("x"), Box::new(TargetRenderer::new(BufferTarget::new(40, 20))));
/// let save = app.shortcuts().add(KeyCombo::parse("Ctrl+S").unwrap(), || println!("save"));
/// app.shortcuts().remove(save);
/// ```
#[derive(Clone, Default)]
pub struct Shortcuts(Rc<RefCell<Registry>>);

impl Shortcuts {
    /// Run `action` on `combo`, with the default policy (Ctrl, Alt or logo
    /// combos always; typing keys only while no text field has the focus).
    pub fn add(&self, combo: KeyCombo, action: impl Fn() + 'static) -> ShortcutId {
        let policy = if combo.types() {
            ShortcutPolicy::UnlessTextFocused
        } else {
            ShortcutPolicy::Always
        };
        self.add_with_policy(combo, policy, action)
    }

    /// Run `action` on `combo` under `policy`.
    pub fn add_with_policy(
        &self,
        combo: KeyCombo,
        policy: ShortcutPolicy,
        action: impl Fn() + 'static,
    ) -> ShortcutId {
        let mut r = self.0.borrow_mut();
        r.next += 1;
        let id = ShortcutId(r.next);
        r.map.entry(combo).or_default().push(Entry {
            id,
            policy,
            when: None,
            action: Rc::new(action),
        });
        id
    }

    /// Like [`add`](Self::add), applying only while `when` returns `true`;
    /// otherwise the key goes on to the focused widget.
    pub fn add_when(
        &self,
        combo: KeyCombo,
        when: impl Fn() -> bool + 'static,
        action: impl Fn() + 'static,
    ) -> ShortcutId {
        let id = self.add(combo, action);
        let mut r = self.0.borrow_mut();
        if let Some(entry) = r.map.get_mut(&combo).and_then(|e| e.last_mut()) {
            entry.when = Some(Rc::new(when));
        }
        id
    }

    /// Forget a shortcut (nothing if it is gone already).
    pub fn remove(&self, id: ShortcutId) {
        let mut r = self.0.borrow_mut();
        r.map.retain(|_, entries| {
            entries.retain(|e| e.id != id);
            !entries.is_empty()
        });
    }

    /// The action for `combo`, if one applies (`text_focused`: a text field
    /// has the focus).
    pub(crate) fn find(&self, combo: &KeyCombo, text_focused: bool) -> Option<Rc<dyn Fn()>> {
        // Cloned out first: a condition may read state an action changes.
        let candidates: Vec<_> = {
            let r = self.0.borrow();
            r.map
                .get(combo)?
                .iter()
                .rev()
                .filter(|e| !(text_focused && e.policy == ShortcutPolicy::UnlessTextFocused))
                .map(|e| (e.when.clone(), Rc::clone(&e.action)))
                .collect()
        };
        candidates
            .into_iter()
            .find(|(when, _)| when.as_ref().is_none_or(|w| w()))
            .map(|(_, action)| action)
    }
}

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod tests;
