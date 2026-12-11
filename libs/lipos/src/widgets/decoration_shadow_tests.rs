// SPDX-License-Identifier: MIT OR Apache-2.0
//! Decoration drop shadows: where they paint and when they repaint.

use super::Decoration;
use crate::canvas::Color;
use crate::prelude::*;
use crate::testing::{render, Harness};

const SIZE: (u32, u32) = (96, 96);
const FILL: Color = Color::rgb(250, 250, 250);

fn at(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

/// A 40×40 card at (20, 20) with the given shadow.
fn card(color: impl Into<Value<Color>>, blur: f32, dx: f32, dy: f32) -> impl IntoNode {
    Decoration::new(bare_card(color, blur, dx, dy)).padding(20.0)
}

/// The same card at (0, 0).
fn bare_card(color: impl Into<Value<Color>>, blur: f32, dx: f32, dy: f32) -> Decoration {
    Decoration::new(Space::new(40.0, 40.0))
        .background(FILL)
        .border_radius(6.0)
        .drop_shadow_color(color)
        .drop_shadow_blur(blur)
        .drop_shadow_offset_x(dx)
        .drop_shadow_offset_y(dy)
}

#[test]
fn a_blurred_shadow_darkens_around_the_box_and_not_inside_it() {
    let plain = render(card(Color::TRANSPARENT, 8.0, 0.0, 4.0), SIZE);
    let shaded = render(card(Color::rgba(0, 0, 0, 160), 8.0, 0.0, 4.0), SIZE);
    let darker = |x, y| at(&shaded, x, y)[1] < at(&plain, x, y)[1];
    assert!(darker(40, 62), "just below the box");
    assert!(
        darker(40, 20 - 2),
        "above too, as the blur reaches past the offset"
    );
    assert!(!darker(40, 62 + 12), "beyond the blur");
    assert_eq!(
        at(&shaded, 40, 40),
        at(&plain, 40, 40),
        "the box covers its shadow"
    );
}

#[test]
fn an_unblurred_shadow_is_the_box_moved_by_the_offset() {
    let black = Color::rgb(0, 0, 0);
    let frame = render(card(black, 0.0, 6.0, 6.0), SIZE);
    assert_eq!(
        at(&frame, 62, 50),
        black.as_bgra_bytes(),
        "right of the box"
    );
    assert_eq!(at(&frame, 50, 62), black.as_bgra_bytes(), "below the box");
    assert_ne!(
        at(&frame, 67, 50),
        black.as_bgra_bytes(),
        "ends at the offset"
    );
    assert_eq!(at(&frame, 40, 40), FILL.as_bgra_bytes());
}

#[test]
fn changing_the_shadow_repaints_all_of_it() {
    let color = Signal::new(Color::rgba(0, 0, 0, 160));
    let mut ui = Harness::new(card(&color, 8.0, 0.0, 4.0), SIZE);
    ui.frame();
    color.set(Color::rgba(200, 0, 0, 160));
    let now = ui.frame();
    assert!(now == render(card(Color::rgba(200, 0, 0, 160), 8.0, 0.0, 4.0), SIZE));
}

#[test]
fn repainting_a_neighbour_keeps_the_shadow_that_falls_on_it() {
    // The translucent strip a column gap under the card changes color only: just its bounds
    // repaint, and the card would be culled without its shadow margin.
    let tint = Signal::new(Paint::from(Color::rgba(0, 0, 200, 90)));
    let tree = |tint: &Signal<Paint>| {
        crate::column![
            bare_card(Color::rgba(0, 0, 0, 160), 16.0, 0.0, 6.0),
            Decoration::new(Space::new(30.0, 20.0)).background(tint),
        ]
    };
    let mut ui = Harness::new(tree(&tint), SIZE);
    ui.frame();
    tint.set(Paint::from(Color::rgba(0, 200, 0, 90)));
    let now = ui.frame();
    assert!(
        now == render(
            tree(&Signal::new(Paint::from(Color::rgba(0, 200, 0, 90)))),
            SIZE
        )
    );
}
