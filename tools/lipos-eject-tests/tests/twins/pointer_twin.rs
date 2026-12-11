// SPDX-License-Identifier: MIT OR Apache-2.0
//! `pointer.lipos` written by hand with the Rust API: a `TouchArea` with
//! hover, right and double clicks, a context menu opened at the pointer and a
//! popup opened below a button.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::pointer;

pub(crate) struct State {
    pub hot: Signal<bool>,
    pub picks: Signal<i32>,
    pub doubles: Signal<i32>,
    pub last: Signal<String>,
    pub wheel: Signal<f32>,
}

fn item(
    label: &str,
    word: &'static str,
    (last, picks): (&Signal<String>, &Signal<i32>),
    menu: &PopupHandle,
) -> Button {
    let (last, picks, menu) = (last.clone(), picks.clone(), menu.clone());
    Button::new(label).on_clicked(move || {
        last.set(String::from(word));
        picks.update(|n| *n += 1);
        menu.close();
    })
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        hot: Signal::new(false),
        picks: Signal::new(0),
        doubles: Signal::new(0),
        last: Signal::new(String::from("none")),
        wheel: Signal::new(0.0),
    };
    let (menu, more) = (PopupHandle::new(), PopupHandle::new());
    let area = TouchArea::new(
        Text::new(
            s.hot
                .map(|h| String::from(if *h { "Over me" } else { "Point here" })),
        )
        .width(120.0)
        .height(30.0),
    )
    .has_hover(s.hot.clone())
    .mouse_cursor(CursorIcon::Pointer)
    .on_secondary_tapped({
        let menu = menu.clone();
        move |p| menu.show_at(p.x, p.y)
    })
    .on_double_tapped({
        let doubles = s.doubles.clone();
        move || doubles.update(|n| *n += 1)
    })
    .on_scrolled({
        let wheel = s.wheel.clone();
        move |_, dy| wheel.update(|w| *w += dy)
    });
    let context = PopupAnchor::new(area).popup(&menu, {
        let (last, picks, menu) = (s.last.clone(), s.picks.clone(), menu.clone());
        // Built anew on each show, as the generated code does.
        move || {
            Decoration::new(lipos::column![
                item("Copy", "copy", (&last, &picks), &menu),
                item("Paste", "paste", (&last, &picks), &menu),
            ])
            .background(Paint::from(Color::rgb(48, 48, 48)))
        }
    });
    let button = PopupAnchor::new(Button::new("More").on_clicked({
        let more = more.clone();
        move || more.show()
    }))
    .popup(&more, {
        let (picks, last) = (s.picks.clone(), s.last.clone());
        move || {
            Decoration::new(Text::new(
                picks.zip(&last).map(|(p, l)| format!("Picked {p}: {l}")),
            ))
            .background(Paint::from(Color::rgb(48, 48, 48)))
        }
    });
    let root = lipos::column![context, button].padding(8.0).gap(4.0);
    (root, s)
}

fn state(s: &State) -> (bool, i32, i32, String, f32) {
    (
        s.hot.value(),
        s.picks.value(),
        s.doubles.value(),
        s.last.value(),
        s.wheel.value(),
    )
}

#[test]
fn pointer_matches_its_rust_twin() {
    let ejected = pointer::Pointer::new();
    let e = State {
        hot: ejected.hot.clone(),
        picks: ejected.picks.clone(),
        doubles: ejected.doubles.clone(),
        last: ejected.last.clone(),
        wheel: ejected.wheel.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        // Hover, open the context menu at the pointer and pick Paste.
        Step::Move(20.0, 20.0),
        Step::RightClick(60.0, 20.0),
        Step::Click(80.0, 70.0),
        // Double click the area; leave it.
        Step::Click(20.0, 20.0),
        Step::Click(20.0, 20.0),
        Step::Wheel(20.0, 20.0, -2.0),
        Step::Wheel(250.0, 150.0, 1.0),
        Step::Move(250.0, 150.0),
        // The More popup shows the last pick; a press outside closes it.
        Step::Click(30.0, 55.0),
        Step::Click(250.0, 150.0),
        Step::RightClick(20.0, 20.0),
        Step::Press(KeyCode::Escape),
    ];
    steps.extend(sweep(300.0, 200.0));
    assert_twins(
        (300, 200),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    let (_, picks, doubles, last, _) = state(&t);
    assert_eq!(
        (picks, last.as_str()),
        (1, "paste"),
        "the context menu picked"
    );
    assert_eq!(doubles, 1);
    assert_eq!(t.wheel.value(), -2.0, "only the wheel over the area");
}
