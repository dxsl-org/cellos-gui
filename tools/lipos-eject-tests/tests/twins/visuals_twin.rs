// SPDX-License-Identifier: MIT OR Apache-2.0
//! `visuals.lipos` written by hand with the Rust API: box properties are a
//! `Decoration` around the widget.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep};
use crate::visuals;

pub(crate) fn app() -> (impl IntoNode, Signal<f32>) {
    let fade = Signal::new(0.5f32);
    let sky = Signal::new(Paint::linear(
        180.0,
        [Color::rgb(58, 123, 213), Color::rgb(0, 210, 255)],
    ));
    let toggle = {
        let fade = fade.clone();
        move || fade.set(if fade.value() > 0.4 { 0.2 } else { 0.8 })
    };
    let rainbow = Paint::linear(
        90.0,
        [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 255, 0),
            Color::rgb(0, 0, 255),
        ],
    );
    let root = lipos::column![
        Decoration::new(Text::new("plain"))
            .background(Color::rgb(255, 238, 170))
            .border_radius(4.0)
            .drop_shadow_color(Color::rgba(0, 0, 0, 0x60))
            .drop_shadow_blur(6.0)
            .drop_shadow_offset_x(1.0)
            .drop_shadow_offset_y(2.0),
        Decoration::new(Text::new("faded"))
            .background(&sky)
            .border_radius(8.0)
            .border_width(2.0)
            .border_color(Color::rgb(34, 68, 136))
            .opacity(&fade),
        Decoration::new(lipos::row![
            Button::new("fade").on_clicked(toggle),
            Card::new(Text::new("card")).background(Color::rgb(221, 255, 221)),
        ])
        .background(rainbow)
        .border_radius(10.0)
        .clip(true),
        Decoration::new(Slider::new(&fade)).opacity(fade.map(|f| if *f > 0.3 { 1.0 } else { 0.6 })),
    ]
    .padding(8.0)
    .gap(6.0);
    (root, fade)
}

#[test]
fn visuals_match_their_rust_twin() {
    let ejected = visuals::Visuals::new();
    let e = ejected.fade.clone();
    let (twin, t) = app();
    assert_twins(
        (240, 200),
        (ejected.into_node(), || *e.get()),
        (twin.into_node(), || *t.get()),
        &sweep(240.0, 200.0),
    );
    assert_ne!(
        *t.get(),
        0.5,
        "the sweep pressed the button or moved the slider"
    );
}
