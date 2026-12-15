// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate std;

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

use super::{LIPOS, LIPOS_DARK, LIPOS_LIGHT};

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

#[test]
fn palettes_map_to_themes() {
    assert_eq!(LIPOS.name(), "Lipos");
    let ptr = |t: &dyn Theme| t as *const dyn Theme as *const u8;
    assert_eq!(ptr(LIPOS.theme(SystemPalette::Dark)), ptr(&LIPOS_DARK));
    assert_eq!(ptr(LIPOS.theme(SystemPalette::Light)), ptr(&LIPOS_LIGHT));
    assert_eq!(ptr(LIPOS.theme(SystemPalette::Paper)), ptr(&LIPOS_LIGHT));
}

#[test]
fn text_is_legible() {
    for t in [&LIPOS_LIGHT, &LIPOS_DARK] {
        assert!(contrast(t.text_primary(), t.bg()) >= 4.5);
        assert!(contrast(t.text_primary(), t.surface()) >= 4.5);
        assert!(contrast(t.text_secondary(), t.bg()) >= 3.0);
        assert!(contrast(t.list_selected_fg(), t.list_selected_bg()) >= 4.5);
        assert!(contrast(t.look.on_accent, t.accent()) >= 4.5);
        // `button` returns text_primary on the button fills.
        for fill in [t.button_normal(), t.button_hovered(), t.button_pressed()] {
            assert!(contrast(t.text_primary(), fill) >= 4.5);
        }
    }
}

#[test]
fn empty_check_boxes_and_radios_stand_out() {
    for t in [&LIPOS_LIGHT, &LIPOS_DARK] {
        for behind in [t.bg(), t.surface(), t.look.raised] {
            assert!(contrast(t.look.mark_border, behind) >= 3.0);
        }
    }
}
