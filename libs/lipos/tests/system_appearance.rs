// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system appearance is process-wide, so these checks run in their own
//! test binary, one after another in one test.

use lipos::animation::{easing, Animated};
use lipos::prelude::*;
use lipos::render::Color;
use lipos::testing::Harness;
use lipos::theme::{
    set_system_appearance, system, system_appearance, system_serial, Contrast, SystemAppearance,
};

fn luminance(c: Color) -> f32 {
    let ch = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

fn contrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Report `appearance` with a fresh serial.
fn report(appearance: SystemAppearance) {
    set_system_appearance(&appearance, system_serial().wrapping_add(1));
}

fn text_height() -> f32 {
    let mut ui = Harness::new(lipos::column![Text::new("Scaled")], (300, 200));
    let frame = ui.frame();
    // Rows (of 300 px BGRA) with any glyph pixel darker than the background.
    let rows = frame
        .chunks(300 * 4)
        .filter(|row| row.chunks(4).any(|px| px[1] < 128))
        .count();
    rows as f32
}

#[test]
fn the_system_appearance_reaches_every_app() {
    let yellow = Color::rgb(255, 235, 59);

    // A bright accent on the light palette is darkened until it reads.
    report(SystemAppearance::DEFAULT.with_accent(Some(yellow)));
    let theme = system();
    assert!(contrast(theme.link(), theme.bg()) >= 5.0, "link reads");
    assert!(contrast(theme.accent(), theme.bg()) >= 3.0, "accent reads");
    assert_ne!(theme.accent(), yellow, "it had to be darkened");
    assert_eq!(theme.check_color(), theme.accent());
    assert_eq!(theme.focus_ring().color, theme.accent());

    // A readable accent is taken as it is, also where the palette overrides
    // the accent family (Paper's link and focus ring).
    let teal = Color::rgb(0, 95, 95);
    report(
        SystemAppearance::DEFAULT
            .with_palette(SystemPalette::Paper)
            .with_accent(Some(teal)),
    );
    let paper = system();
    assert_eq!(paper.accent(), teal);
    assert_eq!(paper.focus_ring().color, teal);
    assert_eq!(paper.link(), teal);
    assert_eq!(paper.surface(), SystemPalette::Paper.theme().surface());
    assert_eq!(system_appearance().accent, Some(teal));

    // High contrast: thicker outlines and focus ring, stronger borders.
    report(SystemAppearance::DEFAULT.with_contrast(Contrast::High));
    let high = system();
    assert_eq!(high.shape().border_width, 2.0);
    assert_eq!(high.focus_ring().width, 3.0);
    assert_eq!(high.border(), SystemPalette::Light.theme().text_secondary());

    // Reduced motion: an animation reaches its target on the next tick.
    report(SystemAppearance::DEFAULT.with_reduced_motion(true));
    let on = Signal::new(false);
    let level = Animated::new(on.map(|o| if *o { 1.0 } else { 0.0 }), 300, easing::linear);
    let mut ui = Harness::new(Animate::new(Space::new(10.0, 10.0)).with(&level), (20, 20));
    ui.frame();
    on.set(true);
    ui.advance(16);
    assert_eq!(*level.signal().get(), 1.0);

    // Text scale: text grows; out-of-range values are clamped.
    report(SystemAppearance::DEFAULT);
    let normal = text_height();
    report(SystemAppearance::DEFAULT.with_text_scale(1.5));
    let large = text_height();
    assert!(
        large > normal * 1.3 && large < normal * 1.7,
        "{normal} -> {large}"
    );
    assert_eq!(
        SystemAppearance::DEFAULT.with_text_scale(9.0).text_scale,
        2.0
    );
    assert_eq!(
        SystemAppearance::DEFAULT
            .with_text_scale(f32::NAN)
            .text_scale,
        1.0
    );

    // Back to the defaults: the palette's own accent.
    report(SystemAppearance::DEFAULT);
    assert_eq!(system().accent(), SystemPalette::Light.theme().accent());
    assert_eq!(system_appearance(), SystemAppearance::DEFAULT);
}
