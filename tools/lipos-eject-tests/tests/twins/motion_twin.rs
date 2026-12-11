// SPDX-License-Identifier: MIT OR Apache-2.0
//! `motion.lipos` written by hand with the Rust API: `Timer`s, an `Animated`
//! color driven by states, and an animated opacity.

use lipos::animation::{easing, Animated};
use lipos::prelude::widget::*;

use super::{assert_twins, Step};
use crate::motion;

pub(crate) fn app() -> (impl IntoNode, (Signal<i32>, Signal<bool>, Signal<f32>)) {
    let (ticks, running, level) = (Signal::new(0), Signal::new(true), Signal::new(0.2f32));
    let step = Signal::new(100);
    let tick = {
        let ticks = ticks.clone();
        move || ticks.update(|n| *n += 1)
    };
    let raise = {
        let level = level.clone();
        move || level.set(0.9)
    };
    let shade = ticks.map(|t| match *t {
        t if t > 20 => Color::rgb(0, 170, 0),
        t if t > 5 => Color::rgb(255, 170, 0),
        _ => Color::rgb(221, 221, 221),
    });
    let background = Animated::new(shade, 200, easing::ease_out);
    let fade = Animated::new(&level, 500, easing::ease_in_out);
    let label = Text::new(ticks.map(|t| format!("ticks: {t}")));
    let shown = Decoration::new(label)
        .background(background.signal().map(|c| Paint::from(*c)))
        .opacity(fade.signal());
    let pause = {
        let (running, ticks) = (running.clone(), ticks.clone());
        move || {
            if running.value() {
                running.set(false);
            } else if ticks.value() > 1000 {
                ticks.set(0);
            } else {
                running.set(true);
            }
        }
    };
    let caption = running.map(|r| String::from(if *r { "Pause" } else { "Resume" }));
    let percent = level.map(|l| format!("{}%", lipos::math::round(*l * 100.0)));
    let root = lipos::column![
        Timer::new(&step).running(&running).on_triggered(tick),
        Timer::new(1000).repeat(false).on_triggered(raise),
        Animate::new(shown).with(&background).with(&fade),
        lipos::row![
            Button::new(caption).on_clicked(pause),
            Decoration::new(Text::new(percent))
                .background(Color::rgb(238, 238, 238))
                .padding(4.0),
        ]
        .gap(4.0)
        .align_items(AlignItems::Center),
    ]
    .padding(8.0)
    .gap(6.0);
    (root, (ticks, running, level))
}

#[test]
fn motion_matches_its_rust_twin() {
    let ejected = motion::Motion::new();
    let e = (
        ejected.ticks.clone(),
        ejected.running.clone(),
        ejected.level.clone(),
    );
    let (twin, t) = app();
    let state = |(ticks, running, level): &(Signal<i32>, Signal<bool>, Signal<f32>)| {
        (ticks.value(), running.value(), level.value())
    };
    // 60 Hz for 2.5 s, pausing halfway with the button.
    let mut steps: Vec<Step> = (0..75).map(|_| Step::Advance(16)).collect();
    steps.push(Step::Click(40.0, 60.0));
    steps.extend((0..75).map(|_| Step::Advance(16)));
    assert_twins(
        (200, 120),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
    let (ticks, running, level) = state(&t);
    assert!(ticks >= 10 && !running, "ticked, then paused: {ticks}");
    assert_eq!(level, 0.9, "the one-shot timer fired");
}
