// SPDX-License-Identifier: MIT OR Apache-2.0
//! `menus.lipos` written by hand with the Rust API: a menu bar, a context
//! menu with a submenu, a check mark and a disabled item, and tooltips.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::menus;

pub(crate) struct State {
    pub last: Signal<String>,
    pub wrap: Signal<bool>,
    pub can_paste: Signal<bool>,
}

fn sets(last: &Signal<String>, word: &'static str) -> impl Fn() + 'static {
    let last = last.clone();
    move || last.set(String::from(word))
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        last: Signal::new(String::from("none")),
        wrap: Signal::new(true),
        can_paste: Signal::new(false),
    };
    let file = Menu::new("File")
        .item(
            MenuItem::new("New")
                .shortcut("Ctrl+N")
                .on_activated(sets(&s.last, "new")),
        )
        .separator()
        .item(MenuItem::new("Quit").on_activated(sets(&s.last, "quit")));
    let view = Menu::new("View").item(MenuItem::new("Wrap lines").checked(&s.wrap).on_activated({
        let wrap = s.wrap.clone();
        move || {
            let value = !wrap.value();
            wrap.set(value);
        }
    }));
    let context = Menu::new("")
        .item(
            MenuItem::new("Copy")
                .shortcut("Ctrl+C")
                .on_activated(sets(&s.last, "copy")),
        )
        .item(
            MenuItem::new("Paste")
                .enabled(&s.can_paste)
                .on_activated(sets(&s.last, "paste")),
        )
        .submenu(
            Menu::new("Case").item(MenuItem::new("UPPER").on_activated(sets(&s.last, "upper"))),
        );
    let note = Decoration::new(
        Text::new(s.last.map(|l| format!("Last: {l}")))
            .width(200.0)
            .height(60.0),
    )
    .tooltip("Right-click for the menu");
    let paste_on = Decoration::new(Button::new("Paste on").on_clicked({
        let can_paste = s.can_paste.clone();
        move || can_paste.set(true)
    }))
    .tooltip("Lets Paste be chosen");
    let root = lipos::column![
        MenuBar::new([file, view]),
        ContextMenuArea::new(note, context),
        paste_on,
    ]
    .gap(0.0);
    (root, s)
}

fn state(s: &State) -> (String, bool, bool) {
    (s.last.value(), s.wrap.value(), s.can_paste.value())
}

#[test]
fn menus_match_their_rust_twin() {
    let ejected = menus::Menus::new();
    let e = State {
        last: ejected.last.clone(),
        wrap: ejected.wrap.clone(),
        can_paste: ejected.can_paste.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        // View > Wrap lines, by the bar and the keys.
        Step::Click(20.0, 12.0),
        Step::Press(KeyCode::Right),
        Step::Press(KeyCode::Down),
        Step::Press(KeyCode::Enter),
        // The context menu: Paste is off, so Down skips it to Case > UPPER.
        Step::RightClick(60.0, 60.0),
        Step::Press(KeyCode::Down),
        Step::Press(KeyCode::Down),
        Step::Press(KeyCode::Right),
        Step::Press(KeyCode::Down),
        Step::Press(KeyCode::Enter),
        // A tooltip over the note.
        Step::Move(80.0, 60.0),
        Step::Advance(600),
        Step::Move(250.0, 250.0),
    ];
    steps.extend(sweep(300.0, 200.0));
    assert_twins(
        (300, 200),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    assert!(!t.wrap.value(), "Wrap lines was chosen");
}
