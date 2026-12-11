// SPDX-License-Identifier: MIT OR Apache-2.0
//! `typography.lipos` written by hand with the Rust API: text styling methods
//! on `Text` and `Button`.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep};
use crate::typography;

pub(crate) fn app() -> (impl IntoNode, Signal<String>) {
    let note = Signal::new(String::from("Lipos draws wrapped text that fits its width"));
    let clicked = {
        let note = note.clone();
        move || note.set(String::from("clicked"))
    };
    let root = lipos::column![
        Text::new("Title")
            .font_size(24.0)
            .font_weight(FontWeight::SemiBold),
        Text::new("Italic aside")
            .color(Color::rgb(85, 102, 119))
            .font_italic(true),
        Text::new("let x = 1;")
            .font_family("mono")
            .font_weight(FontWeight::Bold),
        Text::new("S P A C E D").letter_spacing(2.0),
        Decoration::new(
            Text::new("centered")
                .width(180.0)
                .height(40.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Bottom),
        )
        .background(Color::rgb(238, 238, 255)),
        Text::new("right")
            .width(180.0)
            .horizontal_alignment(HorizontalAlignment::Right),
        Text::new(&note).width(140.0).wrap(TextWrap::WordWrap),
        Text::new(&note).width(140.0).overflow(TextOverflow::Elide),
        Text::new("first\nsecond"),
        Button::new("Bigger")
            .font_size(20.0)
            .font_weight(FontWeight::Bold)
            .on_clicked(clicked),
    ]
    .padding(8.0)
    .gap(4.0);
    (root, note)
}

#[test]
fn typography_matches_its_rust_twin() {
    let ejected = typography::Typography::new();
    let e = ejected.note.clone();
    let (twin, t) = app();
    assert_twins(
        (260, 420),
        (ejected.into_node(), || e.get().clone()),
        (twin.into_node(), || t.get().clone()),
        &sweep(260.0, 420.0),
    );
    assert_eq!(
        *t.get(),
        "clicked",
        "the sweep reached the button below the wrapped text"
    );
}
