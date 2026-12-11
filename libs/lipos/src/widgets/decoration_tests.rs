// SPDX-License-Identifier: MIT OR Apache-2.0
//! Decoration frames: radius, border, opacity and nested clips.

use super::Decoration;
use crate::canvas::{Color, Paint};
use crate::prelude::*;
use crate::testing::render;

const SIZE: (u32, u32) = (64, 48);

fn at(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

fn bgra(c: Color) -> [u8; 4] {
    c.as_bgra_bytes()
}

fn bare() -> [u8; 4] {
    at(&render(Space::new(1.0, 1.0), SIZE), 0, 0)
}

#[test]
fn background_radius_and_border_draw_around_the_child() {
    let (fill, line) = (Color::rgb(20, 120, 220), Color::rgb(250, 200, 0));
    let frame = render(
        Decoration::new(Space::new(40.0, 30.0))
            .background(fill)
            .border_radius(8.0)
            .border_width(3.0)
            .border_color(line),
        SIZE,
    );
    assert_eq!(
        at(&frame, 0, 0),
        bare(),
        "a rounded corner leaves the background"
    );
    assert_eq!(
        at(&frame, 20, 1),
        bgra(line),
        "the border is 3 px inside the top edge"
    );
    assert_eq!(at(&frame, 20, 2), bgra(line));
    assert_eq!(at(&frame, 20, 3), bgra(fill));
    assert_eq!(at(&frame, 20, 15), bgra(fill));
    assert_eq!(
        at(&frame, 45, 15),
        bare(),
        "nothing outside the child's size"
    );
}

#[test]
fn opacity_fades_the_whole_group_once() {
    let red = Color::rgb(255, 0, 0);
    let inner = Decoration::new(Space::new(20.0, 20.0)).background(Color::rgb(0, 0, 255));
    let frame = render(Decoration::new(inner).background(red).opacity(0.5), SIZE);
    let base = bare();
    let px = at(&frame, 5, 5);
    // Blue drawn over red inside one group, then blended at 50 %: no red shows.
    assert!(px[2].abs_diff(base[2] / 2) <= 2, "{px:?} over {base:?}");
    assert!(
        px[0].abs_diff(base[0] / 2 + 128) <= 2,
        "{px:?} over {base:?}"
    );
    assert_eq!(
        render(
            Decoration::new(Space::new(20.0, 20.0))
                .background(red)
                .opacity(0.0),
            SIZE
        ),
        render(Space::new(20.0, 20.0), SIZE)
    );
}

#[test]
fn clip_keeps_the_child_inside_nested_rounded_boxes() {
    let ink = Color::rgb(0, 200, 0);
    let filled = |w: f32, h: f32| Decoration::new(Space::new(w, h)).background(ink);
    let nested = Decoration::new(
        Decoration::new(filled(60.0, 40.0))
            .border_radius(4.0)
            .clip(true),
    )
    .border_radius(12.0)
    .clip(true);
    let frame = render(nested, SIZE);
    let reference = render(
        Decoration::new(Space::new(60.0, 40.0))
            .background(Paint::from(ink))
            .border_radius(12.0),
        SIZE,
    );
    // Clipping blends the arc as filling does, up to rounding.
    for (i, (a, b)) in frame.iter().zip(&reference).enumerate() {
        assert!(
            a.abs_diff(*b) <= 1,
            "the outer, larger radius wins at every corner (byte {i}: {a} vs {b})"
        );
    }
    let unclipped = render(
        Decoration::new(filled(60.0, 40.0)).border_radius(12.0),
        SIZE,
    );
    assert_eq!(
        at(&unclipped, 0, 0),
        bgra(ink),
        "without clip the child covers the corner"
    );
}

#[test]
fn a_changed_property_repaints() {
    let opacity = Signal::new(1.0f32);
    let mut ui = crate::testing::Harness::new(
        Decoration::new(Space::new(30.0, 30.0))
            .background(Color::rgb(200, 0, 0))
            .opacity(&opacity),
        SIZE,
    );
    let before = ui.frame();
    opacity.set(0.25);
    assert!(ui.frame() != before);
}
