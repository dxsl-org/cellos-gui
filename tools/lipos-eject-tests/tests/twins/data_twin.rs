// SPDX-License-Identifier: MIT OR Apache-2.0
//! `data.lipos` written by hand with the Rust API: a table whose sort the
//! app does, a filtering combo box and a sideways-scrolling area.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::data::{self, Person};

pub(crate) struct State {
    pub people: Signal<ModelRc<Person>>,
    pub current: Signal<i32>,
    pub opened: Signal<String>,
    pub country: Signal<String>,
    pub picked: Signal<String>,
}

fn person(name: &str, age: i32) -> Person {
    Person {
        name: String::from(name),
        age,
    }
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let rows = vec![person("Ann", 41), person("Bo", 29), person("Cy", 35)];
    let s = State {
        people: Signal::new(ModelRc::new(VecModel::from(rows))),
        current: Signal::new(-1),
        opened: Signal::new(String::new()),
        country: Signal::new(String::from("Pháp")),
        picked: Signal::new(String::new()),
    };
    let table = TableView::new(&s.people)
        .column(TableColumn::new("Name", |r: &Person| r.name.clone()).width(150.0))
        .column(TableColumn::new("Age", |r: &Person| format!("{}", r.age)))
        .current_row(&s.current)
        .width(280.0)
        .height(120.0)
        .on_sort_requested({
            let people = s.people.clone();
            move |column, _| {
                if column == 1 {
                    people.value().insert(0, person("Di", 50));
                }
            }
        })
        .on_row_activated({
            let (people, opened) = (s.people.clone(), s.opened.clone());
            move |i| opened.set(people.value().row(i).name)
        });
    let countries = ["Việt Nam", "Nhật Bản", "Pháp"].map(String::from).to_vec();
    let combo = ComboBox::new(s.country.clone(), countries)
        .allow_custom()
        .width(180.0)
        .on_selected({
            let picked = s.picked.clone();
            move |v| picked.set(String::from(v))
        });
    let strip = ScrollArea::new(lipos::row![
        Decoration::new(Space::new(400.0, 20.0)).background(Paint::from(Color::rgb(223, 230, 238))),
        Text::new("end"),
    ])
    .horizontal();
    (lipos::column![table, combo, strip].gap(8.0), s)
}

fn state(s: &State) -> (i32, String, String, String, usize) {
    (
        s.current.value(),
        s.opened.value(),
        s.country.value(),
        s.picked.value(),
        s.people.value().len(),
    )
}

#[test]
fn data_matches_its_rust_twin() {
    let ejected = data::Data::new();
    let e = State {
        people: ejected.people.clone(),
        current: ejected.current.clone(),
        opened: ejected.opened.clone(),
        country: ejected.country.clone(),
        picked: ejected.picked.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        Step::Click(60.0, 45.0),
        Step::Press(KeyCode::Down),
        Step::Press(KeyCode::Enter),
        Step::Click(200.0, 10.0),
        Step::Click(60.0, 140.0),
        Step::Press(KeyCode::Down),
        Step::Press(KeyCode::Down),
        Step::Type("\n"),
        Step::Wheel(100.0, 180.0, -1.0),
    ];
    steps.extend(sweep(300.0, 240.0));
    assert_twins(
        (300, 240),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    assert!(t.people.value().len() > 3, "the sort request ran");
    assert_eq!(t.picked.value(), "Nhật Bản");
    assert!(!t.opened.value().is_empty());
}
