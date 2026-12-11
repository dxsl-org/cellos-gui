// SPDX-License-Identifier: MIT OR Apache-2.0
//! `tabs.lipos` written by hand with the Rust API: a `TabWidget` with a bound
//! current tab, a change handler and a title that follows a signal.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::tabs;

pub(crate) struct State {
    pub tab: Signal<i32>,
    pub name: Signal<String>,
    pub switches: Signal<i32>,
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        tab: Signal::new(0),
        name: Signal::new(String::from("Ann")),
        switches: Signal::new(0),
    };
    let to_about = {
        let tab = s.tab.clone();
        move || tab.set(1)
    };
    let switches = s.switches.clone();
    let root = TabWidget::new(&s.tab)
        .tab(
            "General",
            lipos::column![
                TextEdit::new(&s.name),
                Button::new("About").on_clicked(to_about)
            ]
            .padding(8.0)
            .gap(4.0),
        )
        .tab(
            s.switches.map(|n| format!("About {n}")),
            Text::new(s.name.map(|n| format!("Hello, {n}"))),
        )
        .on_changed(move |_| switches.update(|n| *n += 1));
    (root, s)
}

fn state(s: &State) -> (i32, String, i32) {
    (s.tab.value(), s.name.value(), s.switches.value())
}

#[test]
fn tabs_match_their_rust_twin() {
    let ejected = tabs::Tabs::new();
    let e = State {
        tab: ejected.tab.clone(),
        name: ejected.name.clone(),
        switches: ejected.switches.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        // Type on General, switch by title, by key, and by the button.
        Step::Click(100.0, 55.0),
        Step::Press(KeyCode::End),
        Step::Type(" Lê"),
        Step::Click(110.0, 15.0),
        Step::Click(30.0, 15.0),
        Step::Press(KeyCode::Right),
        Step::Press(KeyCode::Home),
        Step::Click(30.0, 90.0),
    ];
    steps.extend(sweep(300.0, 200.0));
    assert_twins(
        (300, 200),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    let (_, name, switches) = state(&t);
    assert_eq!(name, "Ann Lê");
    assert!(
        switches >= 3,
        "the user switched by title and keys: {switches}"
    );
}
