// SPDX-License-Identifier: MIT OR Apache-2.0
//! `controls.lipos` written by hand with the Rust API: a switch, radio
//! groups, a spin box, stepped and vertical sliders and spinners.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep, Step};
use crate::controls;

pub(crate) struct State {
    pub wifi: Signal<bool>,
    pub method: Signal<i32>,
    pub delay: Signal<i32>,
    pub volume: Signal<f32>,
    pub level: Signal<f32>,
    pub changes: Signal<i32>,
}

fn count(changes: &Signal<i32>) -> impl Fn() + Clone + 'static {
    let changes = changes.clone();
    move || changes.update(|n| *n += 1)
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        wifi: Signal::new(false),
        method: Signal::new(0),
        delay: Signal::new(300),
        volume: Signal::new(40.0),
        level: Signal::new(0.25),
        changes: Signal::new(0),
    };
    let c = count(&s.changes);
    let options = |list: &[&str]| list.iter().map(|o| String::from(*o)).collect::<Vec<_>>();
    let controls = lipos::column![
        Switch::new(&s.wifi).label("Wi-Fi").on_toggled({
            let c = c.clone();
            move |_| c()
        }),
        RadioGroup::new(&s.method, options(&["Telex", "VNI", "VIQR"])).on_selected({
            let c = c.clone();
            move |_| c()
        }),
        RadioGroup::new(-1, options(&["A", "B"])).horizontal(),
        SpinBox::new(&s.delay)
            .minimum(0)
            .maximum(1000)
            .step(50)
            .width(140.0)
            .on_changed({
                let c = c.clone();
                move |_| c()
            }),
        Slider::new(&s.volume)
            .minimum(0.0)
            .maximum(100.0)
            .step(10.0)
            .width(160.0),
        lipos::row![Spinner::new(), Spinner::new().progress(&s.level)].gap(4.0),
    ]
    .gap(4.0);
    let vertical = Slider::new(&s.level)
        .vertical()
        .height(120.0)
        .on_changed(move |_| c());
    let root = lipos::row![controls, vertical].gap(8.0);
    (root, s)
}

fn state(s: &State) -> (bool, i32, i32, f32, f32, i32) {
    (
        s.wifi.value(),
        s.method.value(),
        s.delay.value(),
        s.volume.value(),
        s.level.value(),
        s.changes.value(),
    )
}

#[test]
fn controls_match_their_rust_twin() {
    let ejected = controls::Controls::new();
    let e = State {
        wifi: ejected.wifi.clone(),
        method: ejected.method.clone(),
        delay: ejected.delay.clone(),
        volume: ejected.volume.clone(),
        level: ejected.level.clone(),
        changes: ejected.changes.clone(),
    };
    let (twin, t) = app();
    let mut steps = vec![
        Step::Click(10.0, 10.0),
        Step::Press(KeyCode::Space),
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Down),
        Step::Advance(250),
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Up),
        Step::Type("x\n"),
        Step::Wheel(20.0, 112.0, 1.0),
    ];
    steps.extend(sweep(300.0, 200.0));
    steps.push(Step::Advance(400));
    assert_twins(
        (300, 200),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    assert!(t.changes.value() >= 3, "{}", t.changes.value());
}
