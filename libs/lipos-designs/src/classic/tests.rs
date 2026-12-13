// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate std;

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

use super::{CLASSIC, CLASSIC_DARK, CLASSIC_LIGHT};

fn luminance(c: Color) -> f64 {
    let lin = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.039_28 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn themes() -> [(&'static str, &'static dyn Theme); 2] {
    [("light", &CLASSIC_LIGHT), ("dark", &CLASSIC_DARK)]
}

#[test]
fn palettes_map_to_their_themes() {
    let same = |a: &dyn Theme, b: &dyn Theme| core::ptr::addr_eq(a, b);
    assert_eq!(CLASSIC.name(), "Classic");
    assert!(same(CLASSIC.theme(SystemPalette::Light), &CLASSIC_LIGHT));
    assert!(same(CLASSIC.theme(SystemPalette::Paper), &CLASSIC_LIGHT));
    assert!(same(CLASSIC.theme(SystemPalette::Dark), &CLASSIC_DARK));
}

#[test]
fn text_reads_on_backgrounds() {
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
    }
}

#[test]
fn labels_read_on_fills() {
    for (name, t) in themes() {
        for (state, hovered, pressed) in [
            ("idle", false, false),
            ("hovered", true, false),
            ("pressed", false, true),
        ] {
            let face = if pressed {
                t.button_pressed()
            } else if hovered {
                t.button_hovered()
            } else {
                t.button_normal()
            };
            assert!(
                contrast(t.text_primary(), face) >= 4.5,
                "{name}: {state} button label"
            );
        }
        let row = contrast(t.list_selected_fg(), t.list_selected_bg());
        assert!(row >= 4.5, "{name}: selected popup row");
    }
}

#[test]
fn button_label_is_painted_legibly() {
    use lipos::prelude::*;
    use lipos::testing::Harness;
    use lipos::widgets::Button;

    for (palette, t) in [
        (SystemPalette::Light, &CLASSIC_LIGHT),
        (SystemPalette::Dark, &CLASSIC_DARK),
    ] {
        let t: &dyn Theme = t;
        let mut ui = Harness::new(Button::new("MMMM"), (120, 40));
        ui.app().set_design(&CLASSIC);
        ui.app().follow_palette(Signal::new(palette));
        let frame = ui.frame();
        // Inside the bevel, where only the label is drawn on the face.
        let face = t.button_normal();
        let ink = (5..18)
            .flat_map(|y| (6..30).map(move |x| (y * 120 + x) * 4))
            .filter(|&i| contrast(Color::rgb(frame[i + 2], frame[i + 1], frame[i]), face) >= 4.5)
            .count();
        assert!(
            ink >= 10,
            "{palette:?}: label not legible on the face ({ink} ink pixels)"
        );
    }
}
