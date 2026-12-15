// SPDX-License-Identifier: MIT OR Apache-2.0
//! ShortcutArea: shortcuts bound only while the area is in the tree.

extern crate alloc;
use alloc::rc::Rc;
use core::cell::Cell;

use super::ShortcutArea;
use crate::event::{Event, KeyCode, Modifiers};
use crate::shortcuts::KeyCombo;
use crate::signal::Signal;
use crate::testing::Harness;
use crate::widgets::{Text, TextEdit, When};

const CTRL: Modifiers = Modifiers::new(false, true, false, false);

fn counting(runs: &Rc<Cell<u32>>) -> impl Fn() + 'static {
    let runs = Rc::clone(runs);
    move || runs.set(runs.get() + 1)
}

#[test]
fn the_shortcut_runs_while_the_area_is_shown_and_stops_when_it_goes() {
    let runs = Rc::new(Cell::new(0));
    let shown = Signal::new(true);
    let area = ShortcutArea::new(Text::new("page"))
        .shortcut(KeyCombo::parse("Ctrl+K").unwrap(), counting(&runs));
    let mut h = Harness::new(When::new(&shown, area), (200, 80));
    h.frame();
    h.press_with(KeyCode::Char('k'), CTRL);
    assert_eq!(runs.get(), 1, "bound while shown");
    shown.set(false);
    h.frame();
    h.press_with(KeyCode::Char('k'), CTRL);
    assert_eq!(runs.get(), 1, "unbound once the area left the tree");
    shown.set(true);
    h.frame();
    h.press_with(KeyCode::Char('k'), CTRL);
    assert_eq!(runs.get(), 2, "bound again when it came back");
}

/// A key as a keyboard sends it: the press, the character, the release.
fn type_key(h: &mut Harness, c: char) {
    let key = KeyCode::Char(c);
    h.send(&[
        Event::KeyPress {
            key,
            modifiers: Modifiers::default(),
        },
        Event::Char(c),
        Event::KeyRelease { key },
    ]);
}

#[test]
fn a_typing_key_is_left_to_a_focused_text_field() {
    let runs = Rc::new(Cell::new(0));
    let text = Signal::new(alloc::string::String::new());
    let page = crate::column![TextEdit::new(&text), Text::new("page")];
    let area = ShortcutArea::new(page).shortcut(KeyCombo::parse("N").unwrap(), counting(&runs));
    let mut h = Harness::new(area, (240, 120));
    h.frame();
    type_key(&mut h, 'n');
    assert_eq!(runs.get(), 1, "no field focused: the key is the shortcut");
    h.click(20.0, 12.0);
    type_key(&mut h, 'n');
    h.frame();
    assert_eq!(runs.get(), 1, "the focused field typed it");
    assert_eq!(text.get().as_str(), "n");
}
