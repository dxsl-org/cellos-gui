// SPDX-License-Identifier: MIT OR Apache-2.0
//! `pickers.lipos` written by hand with the Rust API: a Vietnamese date
//! picker with a range and a twelve-hour time picker.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::pickers;

pub(crate) struct State {
    pub day: Signal<Date>,
    pub alarm: Signal<Time>,
    pub picks: Signal<i32>,
    pub shown: Signal<String>,
}

fn date(year: i32, month: i32, day: i32) -> Date {
    Date { year, month, day }
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        day: Signal::new(date(2024, 1, 31)),
        alarm: Signal::new(Time {
            hour: 7,
            minute: 30,
        }),
        picks: Signal::new(0),
        shown: Signal::new(String::new()),
    };
    let picker = DatePicker::new(s.day.clone())
        .today(date(2024, 1, 12))
        .labels(DateLabels::vietnamese())
        .minimum(date(2023, 1, 1))
        .maximum(date(2025, 12, 31))
        .on_accepted({
            let (picks, shown) = (s.picks.clone(), s.shown.clone());
            move |d| {
                picks.update(|n| *n += 1);
                shown.set(format!("{}/{}", d.day, d.month));
            }
        });
    let time = TimePicker::new(s.alarm.clone()).twelve_hour();
    let text = s
        .alarm
        .zip(&s.shown)
        .map(|(t, shown)| format!("{}:{} {shown}", t.hour, t.minute));
    (lipos::column![picker, time, Text::new(text)].gap(8.0), s)
}

fn state(s: &State) -> (Date, Time, i32, String) {
    (
        s.day.value(),
        s.alarm.value(),
        s.picks.value(),
        s.shown.value(),
    )
}

#[test]
fn pickers_match_their_rust_twin() {
    let ejected = pickers::Pickers::new();
    let e = State {
        day: ejected.day.clone(),
        alarm: ejected.alarm.clone(),
        picks: ejected.picks.clone(),
        shown: ejected.shown.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        Step::Click(20.0, 10.0),
        Step::Press(KeyCode::Right),
        Step::Press(KeyCode::PageDown),
        Step::Press(KeyCode::Enter),
        Step::Click(14.0, 52.0),
        Step::Press(KeyCode::Up),
        Step::Type("p"),
        Step::Press(KeyCode::Right),
        Step::Type("45"),
    ];
    steps.extend(sweep(300.0, 320.0));
    assert_twins(
        (300, 320),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    assert!(t.picks.value() >= 1);
}
