// SPDX-License-Identifier: MIT OR Apache-2.0
//! Window shortcuts, access keys (Alt+letter) and the input modality that
//! decides whether focus indicators show.

extern crate alloc;
use alloc::rc::Rc;

use super::App;
use crate::event::{Event, EventCx, KeyCode};
use crate::node::Node;
use crate::shortcuts::{KeyCombo, Shortcuts};

/// What recent input says about drawing focus and access keys.
#[derive(Default)]
pub(super) struct InputCues {
    /// The keyboard was used since the last press: the focus ring shows.
    pub(super) focus_visible: bool,
    /// Alt alone is held: access keys are underlined.
    pub(super) mnemonics_visible: bool,
    /// The character a key consumed as a shortcut also produces, eaten.
    suppress_char: Option<char>,
}

impl App {
    /// This window's keyboard shortcuts, checked before the focused widget
    /// sees a key (see [`Shortcuts`]). A [`MenuBar`](crate::widgets::MenuBar)
    /// binds its items' shortcuts here while it is in the tree.
    pub fn shortcuts(&self) -> Shortcuts {
        self.shortcuts.clone()
    }

    /// Note what input came: keys show focus indicators, presses hide them;
    /// Alt alone shows access keys.
    pub(super) fn note_input(&mut self, ev: &Event) {
        let visible = match ev {
            Event::KeyPress { .. } => Some(true),
            Event::MousePress { .. } | Event::TouchBegin { .. } => Some(false),
            _ => None,
        };
        if let Some(v) = visible.filter(|v| *v != self.cues.focus_visible) {
            self.cues.focus_visible = v;
            let ring = self
                .focus
                .current_bounds()
                .filter(|_| self.focused_draws_ring());
            self.repaint_focus(ring);
        }
        let alt = match ev {
            Event::ModifiersChanged(m) => Some(m.alt && !m.ctrl && !m.logo),
            Event::KeyRelease { .. } => None,
            _ => None,
        };
        if let Some(alt) = alt.filter(|a| *a != self.cues.mnemonics_visible) {
            self.cues.mnemonics_visible = alt;
            // Underlines can be anywhere: repaint the window.
            let (w, h) = self.logical_size();
            self.dirty_region.borrow_mut().mark_all(w, h);
        }
    }

    /// A shortcut or an access key for `ev`; `true` when one took it.
    pub(super) fn key_shortcut(&mut self, ev: &Event) -> bool {
        let (key, modifiers) = match ev {
            Event::KeyPress { key, modifiers } => (*key, *modifiers),
            Event::Char(c) => return self.eat_char(*c),
            _ => return false,
        };
        self.cues.suppress_char = None;
        // A modal dialog holds the keyboard: shortcuts of what is behind it
        // wait (its own access keys still work).
        let behind_modal = self.overlays.iter().any(|o| o.blocking);
        let combo = KeyCombo::new(key, modifiers);
        let text_focused = self.focused_text_area().is_some();
        let found = (!behind_modal)
            .then(|| self.shortcuts.find(&combo, text_focused))
            .flatten();
        let taken = if let Some(action) = found {
            action();
            true
        } else {
            match key {
                KeyCode::Char(c) if modifiers.alt && !modifiers.ctrl && !modifiers.logo => {
                    self.activate_mnemonic(c.to_lowercase().next().unwrap_or(c))
                }
                _ => false,
            }
        };
        if let (true, KeyCode::Char(c)) = (taken, key) {
            self.cues.suppress_char = Some(c);
        }
        taken
    }

    /// Whether `c` is the character of a key already consumed (eat it).
    pub(super) fn eat_char(&mut self, c: char) -> bool {
        let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
        self.cues
            .suppress_char
            .take()
            .is_some_and(|s| lower(s) == lower(c))
    }

    /// A key a menu on top consumed: its character is eaten too.
    pub(super) fn consumed_key(&mut self, ev: &Event) {
        if let Event::KeyPress {
            key: KeyCode::Char(c),
            ..
        } = ev
        {
            self.cues.suppress_char = Some(*c);
        }
    }

    /// Activate the first widget of the focus layer, in tab order, whose
    /// access key is `key`.
    fn activate_mnemonic(&mut self, key: char) -> bool {
        let (actions, platform) = (Rc::clone(&self.action_queue), Rc::clone(&self.platform));
        let region = Rc::clone(&self.dirty_region);
        let cx = EventCx::new(&region, &actions).with_platform(&*platform);
        let layer: &mut dyn Node = match self.focus.layer {
            super::app_focus::Layer::Root => &mut *self.root,
            super::app_focus::Layer::Overlay(i) => match self.overlays.get_mut(i) {
                Some(entry) => &mut *entry.widget,
                None => return false,
            },
        };
        fn walk(node: &mut dyn Node, key: char, cx: &EventCx<'_>) -> bool {
            if node.activate_mnemonic(key, cx) {
                return true;
            }
            if !node.children_focusable() {
                return false;
            }
            (0..node.child_count()).any(|i| node.child_mut(i).is_some_and(|c| walk(c, key, cx)))
        }
        walk(layer, key, &cx)
    }
}
