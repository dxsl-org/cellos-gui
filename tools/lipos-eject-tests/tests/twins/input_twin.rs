// SPDX-License-Identifier: MIT OR Apache-2.0
//! `input.lipos` written by hand with the Rust API: text fields, a `KeyArea`, a
//! `FocusHandle` and a disabled button.

use std::rc::Rc;

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::input;

pub(crate) struct State {
    pub name: Signal<String>,
    pub notes: Signal<String>,
    pub pin: Signal<String>,
    pub keys: Signal<i32>,
    pub last: Signal<String>,
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        name: Signal::new(String::from("Ann")),
        notes: Signal::new(String::new()),
        pin: Signal::new(String::new()),
        keys: Signal::new(0),
        last: Signal::new(String::new()),
    };
    let locked = Signal::new(false);
    let name_focus = FocusHandle::new();
    let start: Rc<dyn Fn()> = Rc::new({
        let f = name_focus.clone();
        move || f.focus()
    });
    let (keys, last) = (s.keys.clone(), s.last.clone());
    let pressed = move |e: &KeyEvent| {
        keys.update(|n| *n += 1);
        last.set(e.key.clone());
        e.key == "Enter"
    };
    let last = s.last.clone();
    let released = move |e: &KeyEvent| {
        last.set(format!("released {}", e.key));
        false
    };
    let edited = {
        let last = s.last.clone();
        move |t: &str| last.set(String::from(t))
    };
    let label = s
        .keys
        .zip(&s.last)
        .map(|(k, l)| format!("keys: {k} last: {l}"));
    let toggle = {
        let locked = locked.clone();
        move || locked.set(!locked.value())
    };
    let reset = {
        let keys = s.keys.clone();
        move || keys.set(0)
    };
    let root = lipos::column![
        TextEdit::new(&s.name)
            .max_length(12)
            .on_edited(edited)
            .focus_handle(&name_focus),
        TextEdit::new(&s.notes)
            .placeholder("Notes")
            .multiline(true)
            .font_size(14.0)
            .height(60.0),
        TextEdit::new(&s.pin).password(true).font_family("mono"),
        TextEdit::new("read only").read_only(true),
        KeyArea::new(Decoration::new(Text::new(label)).background(Color::rgb(238, 238, 238)))
            .on_key_pressed(pressed)
            .on_key_released(released),
        lipos::row![
            Button::new("Focus name").on_clicked(move || start()),
            Button::new("Lock").on_clicked(toggle),
        ],
        Decoration::new(Button::new("Reset").on_clicked(reset))
            .enabled(locked.map(|l| !*l))
            .focusable(true),
    ]
    .padding(8.0)
    .gap(6.0);
    (root, s)
}

fn state(s: &State) -> (String, String, String, i32, String) {
    (
        s.name.value(),
        s.notes.value(),
        s.pin.value(),
        s.keys.value(),
        s.last.value(),
    )
}

#[test]
fn input_matches_its_rust_twin() {
    let ejected = input::Input::new();
    let e = State {
        name: ejected.name.clone(),
        notes: ejected.notes.clone(),
        pin: ejected.pin.clone(),
        keys: ejected.keys.clone(),
        last: ejected.last.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        // The name field: end of text, type past the limit.
        Step::Click(100.0, 18.0),
        Step::Press(KeyCode::End),
        Step::Type(" Nguyễn Văn A"),
        // Notes: two lines.
        Step::Click(100.0, 60.0),
        Step::Type("first"),
        Step::Press(KeyCode::Enter),
        Step::Type("second"),
    ];
    steps.extend(sweep(300.0, 320.0));
    assert_twins(
        (300, 320),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    let (name, notes, ..) = state(&t);
    assert_eq!(name.chars().count(), 12, "max_length held: {name}");
    assert!(notes.starts_with("first\nsecond"), "{notes:?}");
}
