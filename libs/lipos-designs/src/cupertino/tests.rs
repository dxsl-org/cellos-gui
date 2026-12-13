// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cupertino's palettes map to its themes, and its colour pairs are legible.

extern crate std;

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

use super::{CUPERTINO, CUPERTINO_DARK, CUPERTINO_LIGHT};
use crate::skin::on;

fn luminance(c: Color) -> f64 {
    let lin = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.040_45 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG 2 contrast ratio of two opaque colours.
fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn themes() -> [&'static dyn Theme; 2] {
    [&CUPERTINO_LIGHT, &CUPERTINO_DARK]
}

#[test]
fn palettes_pick_light_or_dark() {
    let is = |p: SystemPalette, t: &dyn Theme| core::ptr::addr_eq(CUPERTINO.theme(p), t);
    assert!(is(SystemPalette::Light, &CUPERTINO_LIGHT));
    assert!(is(SystemPalette::Paper, &CUPERTINO_LIGHT));
    assert!(is(SystemPalette::Dark, &CUPERTINO_DARK));
    assert_eq!(CUPERTINO.name(), "Cupertino");
}

#[test]
fn text_reads_on_window_and_surface() {
    for t in themes() {
        assert!(contrast(t.text_primary(), t.bg()) >= 4.5);
        assert!(contrast(t.text_primary(), t.surface()) >= 4.5);
        assert!(contrast(t.text_secondary(), t.bg()) >= 3.0);
    }
}

#[test]
fn labels_read_on_their_fills() {
    for t in themes() {
        // `button` returns the primary text colour on every button fill.
        for fill in [t.button_normal(), t.button_hovered(), t.button_pressed()] {
            assert!(contrast(t.text_primary(), fill) >= 4.5, "{fill:?}");
        }
        assert!(contrast(t.text_primary(), t.input_bg()) >= 4.5);
        assert!(contrast(t.list_selected_fg(), t.list_selected_bg()) >= 4.5);
        // Marks and highlighted menu rows: `on(accent)` on the accent.
        assert!(contrast(on(t.accent()), t.accent()) >= 3.0);
    }
}
