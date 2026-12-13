// SPDX-License-Identifier: MIT OR Apache-2.0
use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

use super::{FLUENT, FLUENT_DARK, FLUENT_LIGHT};
use crate::skin::on;

fn lum(c: Color) -> f64 {
    let ch = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn themes() -> [&'static dyn Theme; 2] {
    [&FLUENT_LIGHT, &FLUENT_DARK]
}

#[test]
fn palettes_map_to_themes() {
    let same = |a: &dyn Theme, b: &dyn Theme| core::ptr::addr_eq(a, b);
    assert_eq!(FLUENT.name(), "Fluent");
    assert!(same(FLUENT.theme(SystemPalette::Light), &FLUENT_LIGHT));
    assert!(same(FLUENT.theme(SystemPalette::Paper), &FLUENT_LIGHT));
    assert!(same(FLUENT.theme(SystemPalette::Dark), &FLUENT_DARK));
}

#[test]
fn text_is_legible() {
    for t in themes() {
        assert!(contrast(t.text_primary(), t.bg()) >= 4.5);
        assert!(contrast(t.text_primary(), t.surface()) >= 4.5);
        assert!(contrast(t.text_secondary(), t.bg()) >= 3.0);
    }
}

#[test]
fn labels_are_legible_on_controls() {
    for t in themes() {
        for bg in [t.button_normal(), t.button_hovered()] {
            assert!(contrast(t.text_primary(), bg) >= 4.5);
        }
        // Pressed buttons use the secondary text colour.
        assert!(contrast(t.text_secondary(), t.button_pressed()) >= 4.5);
        // Marks on the accent.
        assert!(contrast(on(t.accent()), t.accent()) >= 4.5);
    }
}
