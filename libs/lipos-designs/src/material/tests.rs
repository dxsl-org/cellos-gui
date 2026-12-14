// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate std;

use lipos::prelude::*;
use lipos::render::Color;
use lipos::testing::Harness;
use lipos::theme::{Design, SystemPalette, Theme};
use lipos::widgets::{Button, TextEdit};

use super::{MaterialLook, MATERIAL, MATERIAL_DARK, MATERIAL_LIGHT};
use crate::skin::Themed;

/// WCAG 2 contrast ratio between two opaque colours.
fn contrast(a: Color, b: Color) -> f64 {
    fn lum(c: Color) -> f64 {
        let ch = |v: u8| {
            let s = f64::from(v) / 255.0;
            if s <= 0.040_45 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn themes() -> [(&'static str, &'static Themed<MaterialLook>); 2] {
    [("light", &MATERIAL_LIGHT), ("dark", &MATERIAL_DARK)]
}

#[test]
fn palettes_pick_their_themes() {
    let is = |p, t: &'static Themed<MaterialLook>| {
        core::ptr::eq(
            MATERIAL.theme(p) as *const dyn Theme as *const (),
            t as *const _ as *const (),
        )
    };
    assert_eq!(MATERIAL.name(), "Material");
    assert!(is(SystemPalette::Light, &MATERIAL_LIGHT));
    assert!(is(SystemPalette::Paper, &MATERIAL_LIGHT));
    assert!(is(SystemPalette::Dark, &MATERIAL_DARK));
}

#[test]
fn text_is_legible() {
    for (name, t) in themes() {
        assert!(
            contrast(t.text_primary(), t.bg()) >= 4.5,
            "{name}: text on bg"
        );
        assert!(
            contrast(t.text_primary(), t.surface()) >= 4.5,
            "{name}: text on surface"
        );
        assert!(
            contrast(t.text_primary(), t.input_bg()) >= 4.5,
            "{name}: text in fields"
        );
        assert!(
            contrast(t.text_secondary(), t.bg()) >= 3.0,
            "{name}: secondary on bg"
        );
        let (sel_bg, sel_fg) = (t.list_selected_bg(), t.list_selected_fg());
        assert!(contrast(sel_fg, sel_bg) >= 4.5, "{name}: selected row");
        assert!(
            contrast(t.accent(), t.bg()) >= 3.0,
            "{name}: accent marks on bg"
        );
    }
}

#[test]
fn button_label_reads_on_every_state() {
    for (name, t) in themes() {
        let label = t.look.on_secondary_container;
        for fill in [t.button_normal(), t.button_hovered(), t.button_pressed()] {
            assert!(contrast(label, fill) >= 4.5, "{name}: label on {fill:?}");
        }
        let accent = t.accent();
        assert!(
            contrast(t.look.on_accent(accent), accent) >= 4.5,
            "{name}: on primary"
        );
        // A system accent gets black or white content.
        let blue = Color::rgb(0, 90, 200);
        assert!(
            contrast(t.look.on_accent(blue), blue) >= 4.5,
            "{name}: on system accent"
        );
    }
}

/// The BGRA pixel at (`x`, `y`) of a `w`-wide frame, as an opaque colour.
fn pixel(frame: &[u8], w: usize, x: usize, y: usize) -> Color {
    let i = (y * w + x) * 4;
    Color::rgb(frame[i + 2], frame[i + 1], frame[i])
}

#[test]
fn button_is_a_tonal_pill() {
    for (palette, t) in [
        (SystemPalette::Light, &MATERIAL_LIGHT),
        (SystemPalette::Dark, &MATERIAL_DARK),
    ] {
        let mut ui = Harness::new(Button::new("Go"), (120, 60));
        ui.app().set_design(&MATERIAL);
        ui.app().follow_palette(Signal::new(palette));
        let frame = ui.frame();
        // Inside the pill, left of the label.
        assert_eq!(
            pixel(&frame, 120, 14, 20),
            t.button_normal(),
            "{palette:?}: fill"
        );
        // The pill's rounded corner shows the background.
        assert_eq!(pixel(&frame, 120, 1, 1), t.bg(), "{palette:?}: corner");
    }
}

#[test]
fn text_fields_inset_their_text_16_px() {
    let mut h = Harness::new(TextEdit::new(std::string::String::from("W")), (200, 60));
    h.app().set_design(&MATERIAL);
    let frame = h.frame();
    let bg = MATERIAL_LIGHT.input_bg();
    // The leftmost column with a glyph pixel, between the field's top and
    // its active indicator line.
    let column = (0..200usize)
        .find(|&x| {
            (8..32usize).any(|y| {
                let o = (y * 200 + x) * 4;
                let px = Color::rgb(frame[o + 2], frame[o + 1], frame[o]);
                px != bg && px.g() < 100
            })
        })
        .expect("the glyph");
    assert!((16..20).contains(&column), "text starts at {column}");
}
